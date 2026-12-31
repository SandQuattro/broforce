use bevy::prelude::*;

use super::spawn::spawn_stack_rubble;
use super::specs::STACK_SPECS;
use super::visuals::sync_visuals;
use super::{
    AlienHeartBoss, FALL_GRAVITY, HEART_EXPLOSION_H, HEART_EXPLOSION_OFF_Y, HEART_EXPLOSION_W,
    HEART_FINISH_DELAY, HEART_FRAME_TIME, HEART_FRAMES, HEART_PAUSE_TIME, HURT_TIME,
    HeartHitTarget, LOOK_OFFSET, LOOK_RANGE, MAX_FALL_SPEED, THINK_RATE, heart_frame_rect,
};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::Blows;
use crate::bosses::{
    BossFightRes, BossIo, InteractiveSprites, fill_boss_bar, spawn_named_boss_bar,
};
use crate::doodads::HeroPlace;
use crate::enemies::BossHpBarFill;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Player};
use crate::terrain::{CellDamageResult, damage_terrain_cell};
use crate::triggers::view_half;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx, next_unit};

/// Applies bullets, melee `StrikeBox`es, and explosions (`Blows`) to every
/// intact `Motor`, `BrokenState` rubble block, `Teeth` piece, and `BossSlugHeart`.
pub fn strike_alien_heart(mut blows: Blows, mut bosses: Query<&mut AlienHeartBoss>) {
    let mut boss_list: Vec<_> = bosses.iter_mut().collect();
    let mut targets = Vec::new();
    let mut shells = Vec::new();
    for (bi, boss) in boss_list.iter().enumerate() {
        for (t, sh) in boss.active_shells() {
            targets.push((bi, t));
            shells.push(sh);
        }
    }
    if shells.is_empty() {
        return;
    }
    for (idx, dmg) in blows.at(&shells) {
        let (bi, target) = targets[idx];
        let boss = &mut *boss_list[bi];
        match target {
            HeartHitTarget::Motor(si) => {
                let s = &mut boss.stacks[si];
                if s.motor_alive {
                    s.motor_hp -= dmg;
                    s.motor_hurt = HURT_TIME;
                }
            }
            HeartHitTarget::Rubble(si, ri) => {
                if let Some(r) = boss.stacks[si].rubble.get_mut(ri) {
                    r.hp -= dmg;
                    r.hurt = HURT_TIME;
                }
            }
            HeartHitTarget::Tooth(ti) => {
                if let Some(t) = boss.teeth.get_mut(ti) {
                    t.hp -= dmg;
                    t.hurt = HURT_TIME;
                }
            }
            HeartHitTarget::Heart => {
                if !boss.dead {
                    boss.heart_hp -= dmg;
                    boss.heart_hurt = HURT_TIME;
                }
            }
        }
    }
}

/// Updates `AlienHeartBoss`: `WallOfGunStacks` wakeup, `GunStack` opening &
/// gravity collapse, `BossSlugHeart` animation + heartbeat SFX, damage/rubble
/// transitions, death chain explosions, and mission victory after `6.0 s`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_alien_heart(
    mut commands: Commands,
    time: Res<Time>,
    sprites: Option<Res<InteractiveSprites>>,
    mut io: BossIo,
    mut res: BossFightRes,
    mut shake: Option<ResMut<CameraShake>>,
    hero: HeroPlace,
    cam_q: Query<(Entity, &Transform), With<ParallaxCamera>>,
    mut bosses: Query<&mut AlienHeartBoss>,
    mut bars: Query<
        (&BossHpBarFill, &mut Sprite, &mut Transform),
        (Without<Player>, Without<ParallaxCamera>),
    >,
    mut visuals: Query<
        (&mut Transform, &mut Sprite),
        (
            Without<Player>,
            Without<ParallaxCamera>,
            Without<BossHpBarFill>,
        ),
    >,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let hero_feet = hero.feet();
    let cam = cam_q.single().ok();

    for mut boss in &mut bosses {
        let boss = &mut *boss;
        let cx = boss.stack_center_x();
        boss.leg_clock += dt;

        // 1. `WallOfGunStacks.Update` / `Think`: open `Stack 1..=6` when player approaches.
        if !boss.opened {
            boss.think_timer += dt;
            if boss.think_timer >= THINK_RATE {
                boss.think_timer -= THINK_RATE;
                let near = hero_feet.is_some_and(|hf| {
                    let look = boss.root + LOOK_OFFSET;
                    let d = hf - look;
                    d.x <= 8.0 && d.x >= -LOOK_RANGE.x && d.y.abs() <= LOOK_RANGE.y
                });
                let hurt = boss.heart_hp < boss.heart_max_hp
                    || boss
                        .stacks
                        .iter()
                        .any(|s| s.motor_hp < STACK_SPECS[s.spec_idx].motor_hp);
                if near || hurt {
                    boss.opened = true;
                    for s in &mut boss.stacks {
                        if STACK_SPECS[s.spec_idx].in_wogs {
                            s.opening = true;
                        }
                    }
                }
            }
        }

        // Spawn boss HP bar once awakened.
        if boss.opened && !boss.hp_bar_spawned {
            boss.hp_bar_spawned = true;
            if let Some((cam_e, _)) = cam {
                spawn_named_boss_bar(
                    &mut commands,
                    cam_e,
                    res.hud.as_deref(),
                    "HEART OF THE HIVE",
                );
            }
        }

        // 2. Process destroyed motors, rubble, and teeth.
        for si in 0..boss.stacks.len() {
            let mut broke_motor = false;
            {
                let s = &mut boss.stacks[si];
                s.motor_hurt = (s.motor_hurt - dt).max(0.0);
                if s.motor_alive && s.motor_hp <= 0 {
                    s.motor_alive = false;
                    s.opening = false;
                    broke_motor = true;
                    commands.entity(s.motor_sprite).try_despawn();
                    for leg in s.legs.drain(..) {
                        for e in leg.segs {
                            commands.entity(e).try_despawn();
                        }
                    }
                    let pos = Vec2::new(cx, s.y + s.open_offset + 16.0);
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 24.0 });
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::BloodDrop {
                            pos,
                            vel: Vec2::new(-40.0, 90.0),
                        },
                    );
                    if let Some(sh) = shake.as_deref_mut() {
                        sh.add(0.25);
                    }
                }
            }
            if broke_motor && let Some(sp) = sprites.as_deref() {
                spawn_stack_rubble(&mut commands, sp, &mut boss.stacks[si], cx);
            }

            let s = &mut boss.stacks[si];
            let mut i = 0;
            while i < s.rubble.len() {
                s.rubble[i].hurt = (s.rubble[i].hurt - dt).max(0.0);
                if s.rubble[i].hp <= 0 {
                    let r = s.rubble.remove(i);
                    let pos = Vec2::new(cx + r.local_pos.x, s.y + s.open_offset + r.local_pos.y);
                    commands.entity(r.sprite).try_despawn();
                    emit_sfx(&mut io.sfx, Sfx::FleshBreak);
                    emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos });
                } else {
                    i += 1;
                }
            }
        }

        let mut ti = 0;
        while ti < boss.teeth.len() {
            boss.teeth[ti].hurt = (boss.teeth[ti].hurt - dt).max(0.0);
            if boss.teeth[ti].hp <= 0 {
                let t = boss.teeth.remove(ti);
                let pos = Vec2::new(cx + t.local_x, boss.crown_y + 12.0);
                commands.entity(t.sprite).try_despawn();
                emit_sfx(&mut io.sfx, Sfx::FleshBreak);
                emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos });
            } else {
                ti += 1;
            }
        }

        // 3. `GunStack.Update`: vertical support & gravity collapse bottom-up (`Stack 0..=8`, then `Stack 9`).
        let mut support_top = boss.terrain_floor_y(&io.grid, boss.stacks[0].y - 64.0);
        for si in 0..boss.stacks.len() {
            let spec = &STACK_SPECS[boss.stacks[si].spec_idx];
            let terrain_y = if si == 0 {
                boss.terrain_floor_y(&io.grid, boss.stacks[si].y - 64.0) + 64.0
            } else {
                boss.terrain_floor_y(&io.grid, boss.stacks[si].y)
            };
            let ground_h = if si == 0 {
                terrain_y.max(boss.root.y + spec.init_y)
            } else {
                terrain_y.max(support_top)
            };

            let s = &mut boss.stacks[si];
            if s.y > ground_h && s.y > -200.0 {
                s.vel_y = (s.vel_y - FALL_GRAVITY * dt).max(-MAX_FALL_SPEED);
                s.y += s.vel_y * dt;
                if s.y <= ground_h {
                    s.y = ground_h;
                    s.vel_y = 0.0;
                }
            } else if s.y < ground_h {
                s.y = ground_h;
                s.vel_y = 0.0;
            }

            // Extension (`open_offset`) when motor alive, collapse back to 0 when motor destroyed.
            if s.motor_alive {
                if s.opening {
                    if s.delay > 0.0 {
                        s.delay -= dt;
                    } else if s.open_offset < spec.open_amount {
                        s.open_vel = spec.open_speed;
                        s.open_offset += s.open_vel * dt;
                        if s.open_offset >= spec.open_amount {
                            s.open_offset = spec.open_amount;
                            s.open_vel = 0.0;
                            s.opening = false;
                        }
                    }
                }
            } else if s.open_offset > 0.0 {
                s.open_vel = (s.open_vel - FALL_GRAVITY * dt).max(-MAX_FALL_SPEED);
                s.open_offset += s.open_vel * dt;
                if s.open_offset <= 0.0 {
                    s.open_offset = 0.0;
                    s.open_vel = 0.0;
                }
            }

            if let Some(top) = boss.stack_top(&boss.stacks[si]) {
                support_top = support_top.max(top);
            }
        }

        // `Stack 9` (the crown carrying the Heart!) rides atop `support_top` (or terrain).
        let crown_ground = boss
            .terrain_floor_y(&io.grid, boss.crown_y)
            .max(support_top);
        if boss.crown_y > crown_ground && boss.crown_y > -200.0 {
            boss.crown_vel_y = (boss.crown_vel_y - FALL_GRAVITY * dt).max(-MAX_FALL_SPEED);
            boss.crown_y += boss.crown_vel_y * dt;
            if boss.crown_y <= crown_ground {
                boss.crown_y = crown_ground;
                boss.crown_vel_y = 0.0;
            }
        } else if boss.crown_y < crown_ground {
            boss.crown_y = crown_ground;
            boss.crown_vel_y = 0.0;
        }

        // 4. `BossSlugHeart.Update` & `Death`: pulsing animation, heartbeat audio, death chain explosions.
        boss.heart_hurt = (boss.heart_hurt - dt).max(0.0);
        if !boss.dead && boss.heart_hp <= 0 {
            boss.dead = true;
            boss.heart_hp = 0;
            boss.heart_frame = 0;
            boss.death_timer = HEART_FINISH_DELAY;
            boss.explosion_timer = 0.0;
            if let Some(pipes) = boss.pipes_sprite.take() {
                commands.entity(pipes).try_despawn();
            }
            if let (Some(sp), Ok((_, mut hsp))) =
                (sprites.as_deref(), visuals.get_mut(boss.heart_sprite))
            {
                hsp.image = sp.alien_heart_bottom_death.clone();
                hsp.rect = Some(heart_frame_rect(0));
                hsp.color = Color::WHITE;
            }
            let hpos = boss.heart_world_pos();
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            emit_vfx(
                &mut io.vfx,
                VfxEvent::Explosion {
                    pos: hpos,
                    radius: 56.0,
                },
            );
            if let Some(sh) = shake.as_deref_mut() {
                sh.add(0.6);
            }
            if let Some(ext) = res.extraction.as_deref_mut() {
                ext.finish_in(HEART_FINISH_DELAY);
            }
        }

        if boss.dead {
            boss.death_timer = (boss.death_timer - dt).max(0.0);
            boss.explosion_timer += dt;
            if boss.explosion_timer > 0.2 {
                boss.explosion_timer -= 0.2 + next_unit(&mut boss.rng) * 0.12;
                let hpos = boss.heart_world_pos();
                let rx = (next_unit(&mut boss.rng) * 2.0 - 1.0) * HEART_EXPLOSION_W;
                let ry = HEART_EXPLOSION_OFF_Y
                    + (next_unit(&mut boss.rng) * 2.0 - 1.0) * HEART_EXPLOSION_H;
                let pos = hpos + Vec2::new(rx, ry);
                emit_sfx(&mut io.sfx, Sfx::Explosion);
                emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 44.0 });
                if let Some(sh) = shake.as_deref_mut() {
                    sh.add(0.45);
                }
                if let Some(eb) = io.enemy_booms.as_deref_mut() {
                    eb.write(EnemyExplosion {
                        pos,
                        radius: 32.0,
                        damage: 25,
                    });
                }
                // `MapController.DamageGround(this, 55, Explosion, 32f, pos.x, pos.y)`
                if let Some(thp) = io.terrain_hp.as_deref_mut() {
                    let cc = cell_of(pos.x);
                    let cr = cell_of(pos.y);
                    for dy in -2..=2 {
                        for dx in -2..=2 {
                            let gx = cc + dx;
                            let gy = cr + dy;
                            if gx < 0
                                || gy < 0
                                || gx >= io.grid.width as i32
                                || gy >= io.grid.height as i32
                            {
                                continue;
                            }
                            let cell_pos = Vec2::new(gx as f32 * TILE, gy as f32 * TILE);
                            if cell_pos.distance(pos) <= 32.0 {
                                let res = damage_terrain_cell(
                                    &mut io.grid,
                                    thp,
                                    gx as usize,
                                    gy as usize,
                                    55,
                                );
                                if matches!(res, CellDamageResult::Destroyed(_))
                                    && let Some(dirty) = io.dirty.as_deref_mut()
                                {
                                    dirty.0 = true;
                                }
                            }
                        }
                    }
                }
            }
        } else {
            // `AnimatedTexture`: 10 frames @ `0.045 s`, pausing `0.275 s` on frame 0.
            if boss.heart_pause_timer > 0.0 {
                boss.heart_pause_timer -= dt;
            } else {
                boss.heart_anim_timer += dt;
                if boss.heart_anim_timer >= HEART_FRAME_TIME {
                    boss.heart_anim_timer -= HEART_FRAME_TIME;
                    boss.heart_frame = (boss.heart_frame + 1) % HEART_FRAMES;
                    if boss.heart_frame == 0 {
                        boss.heart_pause_timer = HEART_PAUSE_TIME;
                    }
                }
            }
            if boss.heart_frame == 1 && boss.heart_last_frame != Some(1) {
                let visible = cam.is_none_or(|(_, ctf)| {
                    let away = (boss.heart_world_pos() - ctf.translation.truncate()).abs();
                    away.cmple(view_half(ctf) + Vec2::splat(64.0)).all()
                });
                if visible {
                    emit_sfx(&mut io.sfx, Sfx::HeartBeat);
                }
            }
            boss.heart_last_frame = Some(boss.heart_frame);
        }

        // Update Boss HP bar.
        if boss.hp_bar_spawned {
            let ratio = (boss.heart_hp as f32 / boss.heart_max_hp.max(1) as f32).clamp(0.0, 1.0);
            fill_boss_bar(&mut bars, ratio);
        }

        // 5. Sync `grid.caged` & all visual transforms/sprites.
        boss.update_cells(&mut io.grid);
        sync_visuals(boss, cx, &mut visuals);
    }
}
