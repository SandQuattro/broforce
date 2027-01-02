#![allow(clippy::type_complexity, clippy::too_many_arguments)]

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::boss_strikes::Bulk;
use crate::bosses::{BossFightRes, BossIo};
use crate::coop::{PlayerSlot, slot_of};
use crate::doodads::{feet_of, nearest};
use crate::enemies::{BossHpBarFill, BossHpBarRoot};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox,
    end_shot,
};
use crate::vfx::{DistortionWaves, VfxEvent, emit_vfx};

use super::ai::step_boss_ai;
use super::spawn::spawn_boss_bar;
use super::{
    FinalBoss, FinalBossArm, FinalBossHeadSprite, FinalBossJaw, FinalBossKind, FinalBossRotor,
    FinalBossSprites, SatanLaserBeam,
};

#[derive(SystemParam)]
pub struct FinalBossExtras<'w> {
    pub sprites: Option<Res<'w, FinalBossSprites>>,
    pub distortion: Option<ResMut<'w, DistortionWaves>>,
    pub triggers: Option<ResMut<'w, crate::triggers::TriggerRuntime>>,
}

/// Steps all 4 endgame campaign bosses (`MammothKopter`, `GoliathMech`,
/// `AlienQueen`, `MegaSatan`) and their `SatanLaserBeam` projectiles.
pub fn update_final_bosses(
    mut commands: Commands,
    time: Res<Time>,
    mut res: BossFightRes,
    mut extras: FinalBossExtras,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut player_q: Query<
        (
            Option<&PlayerSlot>,
            &Transform,
            Option<&PlayerIntro>,
            Option<&mut PlayerLife>,
        ),
        (
            With<Player>,
            Without<FinalBoss>,
            Without<SatanLaserBeam>,
            Without<Bullet>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform),
        (
            Without<StrikeBox>,
            Without<FinalBoss>,
            Without<SatanLaserBeam>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bosses: Query<
        (Entity, &mut FinalBoss, &mut Transform, &mut Sprite),
        (
            Without<SatanLaserBeam>,
            Without<BossHpBarFill>,
            Without<FinalBossArm>,
            Without<FinalBossJaw>,
            Without<FinalBossHeadSprite>,
            Without<FinalBossRotor>,
        ),
    >,
    mut sub_anim: ParamSet<(
        Query<
            &mut Sprite,
            (
                With<FinalBossRotor>,
                Without<FinalBoss>,
                Without<BossHpBarFill>,
            ),
        >,
        Query<
            (&FinalBossArm, &mut Transform),
            (
                Without<Player>,
                Without<Bullet>,
                Without<FinalBoss>,
                Without<SatanLaserBeam>,
                Without<BossHpBarFill>,
            ),
        >,
        Query<
            &mut Transform,
            (
                With<FinalBossJaw>,
                Without<Player>,
                Without<Bullet>,
                Without<FinalBoss>,
                Without<SatanLaserBeam>,
                Without<BossHpBarFill>,
            ),
        >,
        Query<
            &mut Sprite,
            (
                With<FinalBossHeadSprite>,
                Without<FinalBoss>,
                Without<BossHpBarFill>,
            ),
        >,
    )>,
    mut lasers: Query<
        (Entity, &mut SatanLaserBeam, &mut Transform),
        (
            Without<Player>,
            Without<Bullet>,
            Without<BossHpBarFill>,
            Without<FinalBoss>,
        ),
    >,
    mut bar_fill: Query<
        (&BossHpBarFill, &mut Sprite, &mut Transform),
        (
            Without<Player>,
            Without<Bullet>,
            Without<SatanLaserBeam>,
            Without<FinalBoss>,
        ),
    >,
    bar_root: Query<Entity, With<BossHpBarRoot>>,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();
    let heroes: Vec<(PlayerSlot, Vec2)> = player_q
        .iter()
        .filter(|(_, _, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
        })
        .map(|(slot, tf, ..)| (slot_of(slot), feet_of(tf, SPRITE_OFFSET_Y)))
        .collect();
    let is_mortal = |slot: PlayerSlot| {
        let in_mech = (res.piloted.as_deref()).is_some_and(|mechs| mechs.of(slot).is_some());
        !in_mech && !res.buffs.is(slot, |b| b.is_invulnerable())
    };
    let mut doomed: Vec<PlayerSlot> = Vec::new();

    // 1) Step crimson `SatanLaserBeam` projectiles.
    for (le, mut beam, mut ltf) in &mut lasers {
        beam.life -= dt;
        let next = ltf.translation.truncate() + beam.vel * dt;
        ltf.translation.x = next.x;
        ltf.translation.y = next.y;
        let col = ((next.x + TILE * 0.5) / TILE).floor() as i32;
        let row = ((next.y + TILE * 0.5) / TILE).floor() as i32;
        if beam.life <= 0.0 || io.grid.is_solid(col, row) {
            commands.entity(le).try_despawn();
            emit_vfx(&mut io.vfx, VfxEvent::FlamePuff { pos: next });
            continue;
        }
        let struck = heroes.iter().find(|(slot, feet)| {
            (*feet + Vec2::new(0.0, 10.0)).distance(next) <= 14.0 && is_mortal(*slot)
        });
        if let Some((slot, _)) = struck {
            doomed.push(*slot);
            commands.entity(le).try_despawn();
        }
    }

    // 2) Player bullets & explosions vs FinalBosses.
    for (_, mut boss, _, _) in &mut bosses {
        boss.damage_cooldown = (boss.damage_cooldown - dt).max(0.0);
        boss.damaged_this_frame = false;
    }
    for (be, mut b, btf) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = b.def.damage.max(1);
        for (_, mut boss, bosstf, _) in &mut bosses {
            if boss.is_hit(&bosstf, bp) {
                boss.hurt(dmg);
                emit_vfx(
                    &mut io.vfx,
                    if boss.bleeds() {
                        VfxEvent::BloodDrop {
                            pos: bp,
                            vel: Vec2::new(0.0, 75.0),
                        }
                    } else {
                        VfxEvent::BarrelSparks { pos: bp }
                    },
                );
                b.pierce_left -= 1;
                if b.pierce_left <= 0 {
                    end_shot(&mut commands, &mut io.sfx, &mut io.vfx, be, &b, bp);
                }
                break;
            }
        }
    }

    for blast in &blasts {
        for (_, mut boss, bosstf, _) in &mut bosses {
            if !boss.dead
                && bosstf.translation.truncate().distance(blast.pos)
                    <= blast.radius + boss.kind.hit_half().x
            {
                boss.hurt(blast.damage);
                boss.hp = boss.hp.max(0);
            }
        }
    }

    // 3) Boss AI, Phase-2 transformations, attacks, and death sequences!
    let mut active_ratio: Option<f32> = None;
    let mut any_mega_damaged = false;
    let elapsed = time.elapsed_secs();

    for (be, mut boss, mut tf, mut sp) in &mut bosses {
        let pos = tf.translation.truncate();
        let hero_feet = nearest(heroes.iter().map(|(_, feet)| *feet), pos);
        if !boss.hp_bar_spawned
            && let Some(hf) = hero_feet
            && (hf.x - pos.x).abs() <= 270.0
            && (hf.y - pos.y).abs() <= 190.0
            && let Ok(cam) = cam_q.single()
        {
            boss.alerted = true;
            boss.hp_bar_spawned = true;
            spawn_boss_bar(&mut commands, cam, res.hud.as_deref(), boss.kind.title());
        }

        // Phase-2 transformation at <= 50% HP!
        if !boss.phase2 && boss.hp * 2 <= boss.max_hp && boss.hp > 0 {
            boss.phase2 = true;
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            if let Some(dw) = extras.distortion.as_deref_mut() {
                dw.spawn_shockwave(pos);
            }
            if boss.kind == FinalBossKind::MegaSatan
                && let Some(tr) = extras.triggers.as_deref_mut()
            {
                tr.view.ease_to(1.33, 4.0);
            }
            if let Some(fbs) = extras.sprites.as_deref()
                && boss.kind == FinalBossKind::AlienQueen
            {
                sp.image = fbs.alien_queen_damaged.clone();
            }
        }
        if boss.kind == FinalBossKind::MegaSatan && boss.phase2 {
            any_mega_damaged = true;
        }

        if boss.hp <= 0 && !boss.dead {
            boss.dead = true;
            boss.death_timer = 0.0;
            if let Some(tr) = extras.triggers.as_deref_mut() {
                tr.view.ease_to(0.66, 2.5);
            }
            if let Some(end) = res.extraction.as_deref_mut() {
                end.finish_in(boss.kind.end_delay());
                if boss.kind == FinalBossKind::MegaSatan {
                    end.protect(10.0);
                }
            }
        }

        if boss.dead {
            boss.death_timer -= dt;
            if boss.death_timer <= 0.0 {
                boss.death_timer = 0.10;
                if boss.death_blasts > 0 {
                    boss.death_blasts -= 1;
                    let h = boss.kind.hit_half();
                    let bpos = pos
                        + Vec2::new(
                            (boss.death_blasts as f32 * 43.0).sin() * h.x * 0.8,
                            (boss.death_blasts as f32 * 29.0).cos() * h.y * 0.8,
                        );
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::Explosion {
                            pos: bpos,
                            radius: 52.0,
                        },
                    );
                } else {
                    commands.entity(be).try_despawn();
                    for r in &bar_root {
                        commands.entity(r).try_despawn();
                    }
                    continue;
                }
            }
        } else if boss.alerted
            && let Some(hf) = hero_feet
        {
            boss.anim_timer += dt;
            boss.attack_timer -= dt;
            let dx = hf.x - pos.x;
            if dx.abs() > 14.0 {
                boss.facing = dx.signum();
            }
            step_boss_ai(
                &mut commands,
                &mut boss,
                &mut tf,
                &mut sp,
                pos,
                hf,
                dx,
                elapsed,
                dt,
                &io.grid,
                res.doodad_sprites.as_deref(),
                extras.sprites.as_deref(),
                &mut io.sfx,
            );
        }
        if boss.hp_bar_spawned {
            active_ratio = Some((boss.hp as f32 / boss.max_hp.max(1) as f32).clamp(0.0, 1.0));
        }
    }

    // Animate child rotors, slamming arms, chomping jaw, and damaged MegaSatan head!
    let rotor_frame = ((elapsed / 0.02) as usize) % 4;
    for mut rsp in &mut sub_anim.p0() {
        rsp.rect = Some(Rect::new(
            rotor_frame as f32 * 96.0,
            0.0,
            (rotor_frame + 1) as f32 * 96.0,
            16.0,
        ));
    }
    for (arm, mut atf) in &mut sub_anim.p1() {
        atf.rotation = Quat::from_rotation_z((elapsed * 3.2 * arm.side).sin() * 0.22);
    }
    for mut jtf in &mut sub_anim.p2() {
        jtf.translation.y = 22.0 + (elapsed * 5.5).sin() * 4.5;
    }
    if any_mega_damaged && let Some(fbs) = extras.sprites.as_deref() {
        for mut hsp in &mut sub_anim.p3() {
            hsp.image = fbs.mega_satan_head_damaged.clone();
        }
    }

    if let Some(ratio) = active_ratio {
        for (fill, mut sp, mut tf) in &mut bar_fill {
            let w = (fill.full_w * ratio).max(0.0);
            sp.custom_size = Some(Vec2::new(w, 8.0));
            tf.translation.x = -(fill.full_w - w) * 0.5;
        }
    }

    for (slot, tf, _, life) in &mut player_q {
        let Some(mut life) = life.filter(|life| !life.dead) else {
            continue;
        };
        if !doomed.contains(&slot_of(slot)) {
            continue;
        }
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
        if let Some(eb) = io.enemy_booms.as_deref_mut() {
            eb.write(EnemyExplosion {
                pos: feet_of(tf, SPRITE_OFFSET_Y),
                radius: 20.0,
                damage: 20,
            });
        }
    }
}
