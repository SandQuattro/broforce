//! `AlienGiantSandWorm`: a worm that leaps out of the ground.

use std::collections::VecDeque;

use bevy::prelude::*;

use super::{
    BossFightRes, BossIo, InteractiveSprites, fill_boss_bar, ground_top_at, spawn_named_boss_bar,
};
use crate::audio::{Sfx, emit_sfx};
use crate::boss_strikes::Bulk;
use crate::coop::{PlayerSlot, slot_of};
use crate::doodads::{feet_of, nearest};
use crate::enemies::{BossHpBarFill, BossHpBarRoot};
use crate::parallax::ParallaxCamera;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox,
    end_shot,
};
use crate::terrain::{TerrainGrid, blast_ground};
use crate::vfx::{VfxEvent, emit_vfx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandwormPhase {
    Burrowing,
    Leaping,
    Dying,
}

/// `AlienGiantSandWorm` (`DoodadType::AlienGiantSandWorm = 44`): giant
/// burrowing segmented worm boss that erupts from underground carving tunnels,
/// arcs overhead, and explodes segment-by-segment on death!
#[derive(Component, Debug, Clone)]
pub struct AlienSandwormBoss {
    pub hp: i32,
    pub max_hp: i32,
    pub phase: SandwormPhase,
    pub pos: Vec2,
    pub vel: Vec2,
    pub anchor_y: f32,
    pub timer: f32,
    pub anim_timer: f32,
    pub carve_timer: f32,
    pub trail: VecDeque<Vec2>,
    pub segments: Vec<Entity>,
    pub hp_bar_spawned: bool,
    pub death_blasts: u8,
    pub coop_scaled: bool,
}

#[derive(Component)]
pub struct SandwormSegment {
    pub index: usize,
}

pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    pos: Vec2,
    z_head: f32,
) {
    let anchor_y = ground_top_at(grid, pos);
    let start = Vec2::new(pos.x, anchor_y - 44.0);
    let mut segments = Vec::with_capacity(8);
    for i in 0..8 {
        let is_tail = i == 7;
        let (rect, sz) = if is_tail {
            (Rect::new(0.0, 232.0, 104.0, 318.0), Vec2::new(42.0, 36.0))
        } else {
            let s = 1.0 - (i as f32) * 0.035;
            (Rect::new(12.0, 134.0, 82.0, 206.0), Vec2::splat(38.0 * s))
        };
        let seg_ent = commands
            .spawn((
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(rect),
                    custom_size: Some(sz),
                    ..default()
                },
                Transform::from_xyz(
                    start.x,
                    start.y - (i as f32 + 1.0) * 18.0,
                    z_head - 0.05 - (i as f32) * 0.004,
                ),
                SandwormSegment { index: i },
            ))
            .id();
        segments.push(seg_ent);
    }
    let mut trail = VecDeque::with_capacity(128);
    for i in 0..48 {
        trail.push_back(Vec2::new(start.x, start.y - (i as f32) * 4.0));
    }
    commands.spawn((
        Sprite {
            image: sprites.sandworm_body.clone(),
            rect: Some(Rect::new(0.0, 0.0, 144.0, 128.0)),
            custom_size: Some(Vec2::new(62.0, 56.0)),
            ..default()
        },
        Transform::from_xyz(start.x, start.y, z_head),
        AlienSandwormBoss {
            // `AlienMiniBoss SandWorm` prefab `health = 150`.
            hp: 150,
            max_hp: 150,
            phase: SandwormPhase::Burrowing,
            pos: start,
            vel: Vec2::new(0.0, 180.0),
            anchor_y,
            timer: 0.75,
            anim_timer: 0.0,
            carve_timer: 0.0,
            trail,
            segments,
            hp_bar_spawned: false,
            death_blasts: 10,
            coop_scaled: false,
        },
    ));
}

/// Its fight and its health bar.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_sandworm(
    mut commands: Commands,
    time: Res<Time>,
    res: BossFightRes,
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
            Without<AlienSandwormBoss>,
            Without<SandwormSegment>,
            Without<Bullet>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform),
        (
            Without<StrikeBox>,
            Without<AlienSandwormBoss>,
            Without<SandwormSegment>,
            Without<BossHpBarFill>,
        ),
    >,
    mut worms: Query<
        (Entity, &mut AlienSandwormBoss, &mut Transform, &mut Sprite),
        (Without<SandwormSegment>, Without<BossHpBarFill>),
    >,
    mut worm_segs: Query<(&SandwormSegment, &mut Transform), Without<BossHpBarFill>>,
    mut bar_fill: Query<(&BossHpBarFill, &mut Sprite, &mut Transform)>,
    bar_root: Query<Entity, With<BossHpBarRoot>>,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let players = res.roster.as_deref().map_or(1, |r| r.joined_count());
    for (_, mut w, _, _) in &mut worms {
        if !w.coop_scaled {
            w.coop_scaled = true;
            if players > 1 {
                let scaled = crate::boss_strikes::scale_coop_hp(w.max_hp, players, 0.33);
                w.hp = scaled;
                w.max_hp = scaled;
            }
        }
    }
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

    for (be, mut b, btf) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = b.def.damage.max(1);
        let mut hit = false;
        for (_, mut w, wtf, _) in &mut worms {
            if w.is_hit(&wtf, bp) {
                w.hurt(dmg);
                hit = true;
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::BloodDrop {
                        pos: bp,
                        vel: Vec2::new(0.0, 60.0),
                    },
                );
                break;
            }
        }
        if hit {
            b.pierce_left -= 1;
            if b.pierce_left <= 0 {
                end_shot(&mut commands, &mut io.sfx, &mut io.vfx, be, &b, bp);
            }
        }
    }

    for blast in &blasts {
        for (_, mut w, wtf, _) in &mut worms {
            if w.phase != SandwormPhase::Dying
                && wtf.translation.truncate().distance(blast.pos) <= blast.radius + 36.0
            {
                w.hp = (w.hp - blast.damage.max(14)).max(0);
            }
        }
    }

    let mut active_boss_ratio: Option<f32> = None;

    for (we, mut w, mut wtf, mut wsp) in &mut worms {
        let hero_feet = nearest(heroes.iter().map(|(_, feet)| *feet), w.pos);
        if !w.hp_bar_spawned
            && let Some(hf) = hero_feet
            && (hf.x - w.pos.x).abs() <= 260.0
            && let Ok(cam) = cam_q.single()
        {
            w.hp_bar_spawned = true;
            spawn_named_boss_bar(&mut commands, cam, res.hud.as_deref(), "ALIEN SANDWORM");
        }
        if w.hp <= 0 && w.phase != SandwormPhase::Dying {
            w.phase = SandwormPhase::Dying;
            w.timer = 0.0;
        }
        match w.phase {
            SandwormPhase::Burrowing => {
                w.timer -= dt;
                if let Some(hf) = hero_feet {
                    let target_x = hf.x
                        + if (hf.x - w.pos.x).abs() < 40.0 {
                            48.0
                        } else {
                            0.0
                        };
                    w.pos.x += (target_x - w.pos.x).clamp(-90.0 * dt, 90.0 * dt);
                }
                w.pos.y = w.anchor_y - 42.0;
                if w.timer <= 0.0 {
                    w.phase = SandwormPhase::Leaping;
                    let dir = hero_feet
                        .map(|hf| if hf.x >= w.pos.x { 1.0 } else { -1.0 })
                        .unwrap_or(-1.0);
                    w.vel = Vec2::new(dir * 125.0, 295.0);
                    w.timer = 2.4;
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::CeilingDebris {
                            pos: Vec2::new(w.pos.x, w.anchor_y),
                            stone: false,
                        },
                    );
                }
            }
            SandwormPhase::Leaping => {
                w.vel.y -= 390.0 * dt;
                let step = w.vel * dt;
                w.pos += step;
                w.carve_timer -= dt;
                if w.carve_timer <= 0.0 {
                    w.carve_timer = 0.07;
                    // `AlienSandWorm`: 10 points of `DamageGroundLocal`.
                    if let Some(hp) = io.terrain_hp.as_deref_mut()
                        && !blast_ground(&mut io.grid, hp, w.pos, 36.0, 10).is_empty()
                        && let Some(dirty) = io.dirty.as_deref_mut()
                    {
                        dirty.0 = true;
                    }
                }
                let bitten = heroes.iter().filter(|(slot, feet)| {
                    (*feet + Vec2::new(0.0, 12.0)).distance(w.pos) <= 28.0 && is_mortal(*slot)
                });
                doomed.extend(bitten.map(|(slot, _)| *slot));
                if w.vel.y < 0.0 && w.pos.y <= w.anchor_y - 46.0 {
                    w.phase = SandwormPhase::Burrowing;
                    w.timer = 1.15;
                }
            }
            SandwormPhase::Dying => {
                w.timer -= dt;
                if w.timer <= 0.0 {
                    w.timer = 0.10;
                    if w.death_blasts > 0 {
                        w.death_blasts -= 1;
                        let idx = (w.death_blasts as usize).min(w.trail.len().saturating_sub(1));
                        let bpos = w.trail.get(idx * 4).copied().unwrap_or(w.pos);
                        emit_sfx(&mut io.sfx, Sfx::Explosion);
                        emit_vfx(
                            &mut io.vfx,
                            VfxEvent::Explosion {
                                pos: bpos,
                                radius: 46.0,
                            },
                        );
                    } else {
                        for seg in w.segments.drain(..) {
                            commands.entity(seg).try_despawn();
                        }
                        commands.entity(we).try_despawn();
                        for r in &bar_root {
                            commands.entity(r).try_despawn();
                        }
                        continue;
                    }
                }
            }
        }
        // Record trail & follow trailing armored segments at 20 px spacing!
        let cur_pos = w.pos;
        if w.trail
            .front()
            .is_none_or(|&front| front.distance(cur_pos) >= 4.0)
        {
            w.trail.push_front(cur_pos);
            while w.trail.len() > 96 {
                w.trail.pop_back();
            }
        }
        for &seg_e in &w.segments {
            if let Ok((seg, mut stf)) = worm_segs.get_mut(seg_e) {
                let sample_idx = ((seg.index + 1) * 5).min(w.trail.len().saturating_sub(1));
                if let Some(&sp) = w.trail.get(sample_idx) {
                    stf.translation.x = sp.x;
                    stf.translation.y = sp.y;
                    let ahead = w
                        .trail
                        .get(sample_idx.saturating_sub(2))
                        .copied()
                        .unwrap_or(w.pos);
                    let dir = ahead - sp;
                    if dir.length_squared() > 1.0 {
                        stf.rotation = Quat::from_rotation_z(dir.y.atan2(dir.x));
                    }
                }
            }
        }
        wtf.translation.x = w.pos.x;
        wtf.translation.y = w.pos.y;
        let angle = w.vel.y.atan2(w.vel.x);
        wtf.rotation = Quat::from_rotation_z(angle);
        w.anim_timer += dt;
        let jaw_open = ((w.anim_timer / 0.14) as usize).is_multiple_of(2);
        wsp.rect = Some(if jaw_open {
            Rect::new(0.0, 0.0, 144.0, 128.0)
        } else {
            Rect::new(152.0, 0.0, 296.0, 128.0)
        });
        if w.hp_bar_spawned {
            active_boss_ratio = Some((w.hp as f32 / w.max_hp.max(1) as f32).clamp(0.0, 1.0));
        }
    }

    if let Some(ratio) = active_boss_ratio {
        fill_boss_bar(&mut bar_fill, ratio);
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

/// Pure visual trailing-segment sync for remote Clients: tracks each replicated
/// `AlienSandwormBoss` head transform along its trail so all 8 armored body/tail
/// segments slither behind the head identically to Host.
#[allow(clippy::type_complexity)]
pub fn sync_sandworm_segments(
    mut worms: Query<(&mut AlienSandwormBoss, &Transform)>,
    mut worm_segs: Query<(&SandwormSegment, &mut Transform), Without<AlienSandwormBoss>>,
) {
    for (mut w, wtf) in &mut worms {
        let cur_pos = wtf.translation.truncate();
        w.pos = cur_pos;
        if w.trail
            .front()
            .is_none_or(|&front| front.distance(cur_pos) >= 4.0)
        {
            w.trail.push_front(cur_pos);
            while w.trail.len() > 96 {
                w.trail.pop_back();
            }
        }
        for &seg_e in &w.segments {
            if let Ok((seg, mut stf)) = worm_segs.get_mut(seg_e) {
                let sample_idx = ((seg.index + 1) * 5).min(w.trail.len().saturating_sub(1));
                if let Some(&sp) = w.trail.get(sample_idx) {
                    stf.translation.x = sp.x;
                    stf.translation.y = sp.y;
                    let ahead = w
                        .trail
                        .get(sample_idx.saturating_sub(2))
                        .copied()
                        .unwrap_or(cur_pos);
                    let dir = ahead - sp;
                    if dir.length_squared() > 1.0 {
                        stf.rotation = Quat::from_rotation_z(dir.y.atan2(dir.x));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{flat_grid, test_player};
    use super::*;
    use crate::extraction::{ExtractionPhase, ExtractionState, update_extraction};
    use crate::terrain::TerrainDirty;
    use std::time::Duration;

    #[test]
    fn a_sandworm_leaps_carves_the_ground_and_ends_no_level() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(TerrainDirty(false));
        app.insert_resource(ExtractionState::default());
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_sandworm,
                update_extraction,
            )
                .chain(),
        );
        app.init_resource::<crate::flow::MissionFail>();
        let worm = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(160.0, 0.0, 0.0),
                AlienSandwormBoss {
                    hp: 20,
                    max_hp: 180,
                    phase: SandwormPhase::Burrowing,
                    pos: Vec2::new(160.0, 0.0),
                    vel: Vec2::new(0.0, 200.0),
                    anchor_y: 40.0,
                    timer: 0.05,
                    anim_timer: 0.0,
                    carve_timer: 0.0,
                    trail: VecDeque::new(),
                    segments: vec![],
                    hp_bar_spawned: false,
                    death_blasts: 2,
                    coop_scaled: false,
                },
            ))
            .id();
        app.world_mut().spawn(test_player(Vec2::new(80.0, 40.0)));
        for _ in 0..25 {
            app.update();
        }
        assert_eq!(
            app.world()
                .entity(worm)
                .get::<AlienSandwormBoss>()
                .unwrap()
                .phase,
            SandwormPhase::Leaping
        );
        // `AlienMinibossSandWorm` ends no level.
        let wpos = app
            .world()
            .entity(worm)
            .get::<AlienSandwormBoss>()
            .unwrap()
            .pos;
        app.world_mut()
            .resource_mut::<Messages<Explosion>>()
            .write(Explosion {
                pos: wpos,
                radius: 40.0,
                damage: 50,
                ..default()
            });
        for _ in 0..40 {
            app.update();
        }
        assert!(app.world().get_entity(worm).is_err());
        let end = app.world().resource::<ExtractionState>();
        assert_eq!(end.phase, ExtractionPhase::Inactive);
    }
}
