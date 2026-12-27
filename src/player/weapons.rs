//! Primary projectile helpers and bullet simulation (`update_bullets`).

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, TerrainHealth, collides_solid_centered, damage_terrain_cell,
    sweep_hit_solid_cell, sweep_solid_centered,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::*;

/// Spawn a primary player projectile consistently across standard weapons,
/// Brominator/BroCeasar miniguns, and BroboCop Auto-9 charged bursts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_primary_shot(
    commands: &mut Commands,
    pos: Vec2,
    vel: Vec2,
    pdef: bro_defs::ProjectileDef,
    pierce: i32,
    image: Option<Handle<Image>>,
    color: Color,
    facing_left: bool,
) -> Entity {
    commands
        .spawn((
            Bullet {
                vel,
                life: pdef.life,
                anim_time: 0.0,
                def: pdef,
                pierce_left: pierce,
                hit_cooldown: 0.0,
            },
            Sprite {
                image: image.unwrap_or_default(),
                rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
                custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
                color,
                flip_x: facing_left,
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, Z_BULLET),
        ))
        .id()
}

pub(super) fn spread_next(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let unit = ((*state >> 8) as f32) / ((1u32 << 24) as f32);
    (unit * 2.0 - 1.0) * BULLET_SPREAD
}

#[derive(SystemParam)]
pub struct ShotEnv<'w> {
    pub cutscene: Option<Res<'w, CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub buffs: Option<ResMut<'w, ActiveSpecialBuffs>>,
    pub active_bro: Option<Res<'w, ActiveBroDef>>,
    pub shake: Option<ResMut<'w, CameraShake>>,
    pub flash: Option<ResMut<'w, crate::flow::ScreenFlash>>,
    pub panics: Option<ResMut<'w, Messages<PanicPulse>>>,
}

/// `Projectile.MakeEffects`: the pop where a shot ends. A class that is missing
/// here has an effect of its own or is a strike and no shot in the original.
pub(crate) fn emit_shot_end(vfx: &mut Option<ResMut<Messages<VfxEvent>>>, class: &str, pos: Vec2) {
    let event = match class {
        "BrocheteMachete"
        | "BroxmasSpecialKnife"
        | "BulletBroHard"
        | "BulletDesperabro"
        | "BulletGuidedRobrocop"
        | "BulletRambro"
        | "BulletSeeking"
        | "BulletSnakeBroskin"
        | "Projectile" => VfxEvent::ProjectilePop { pos, large: false },
        "ThrowingKnife" => VfxEvent::WhitePop { pos },
        _ => return,
    };
    emit_vfx(vfx, event);
}

/// Ends a shot in something that stops it: the blast of an explosive one
/// (`Rocket.HitUnits`), or its pop.
pub(crate) fn end_shot(
    commands: &mut Commands,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    shot: Entity,
    def: &bro_defs::ProjectileDef,
    pos: Vec2,
) {
    let boom = Explosion {
        pos,
        radius: def.explode_range,
        damage: def.damage.max(1),
    };
    if def.class == "RocketTankbro" {
        super::bros::tank_bro::spawn_bazooka_blast(commands, pos, sfx, vfx, &mut None, &mut None);
    } else if def.explode_range > 0.0 {
        if def.class == "NoisyCricket" {
            commands.write_message(NoisyExplosion(boom));
        } else {
            commands.write_message(boom);
        }
    }
    if def.class == "SlimeDrop" {
        super::bros::seth_brondle::burst_slime(
            commands,
            sfx.as_deref_mut(),
            vfx.as_deref_mut(),
            pos,
        );
    }
    emit_shot_end(vfx, def.class, pos);
    commands.entity(shot).try_despawn();
}

/// `raycastHit.point + raycastHit.normal * 3f` for a shot that comes from
/// `from` and stops at `hit` in front of a solid cell.
pub(crate) fn ring_at_wall(from: Vec2, hit: Vec2, (tx, ty): (usize, usize)) -> Vec2 {
    let center = Vec2::new(tx as f32, ty as f32) * TILE;
    let side = from - center;
    let out = TILE * 0.5 + 3.0;
    if side.x.abs() >= side.y.abs() {
        Vec2::new(center.x + side.x.signum() * out, hit.y)
    } else {
        Vec2::new(hit.x, center.y + side.y.signum() * out)
    }
}

/// Half the size of a shot that meets a block.
pub fn shot_half(def: &bro_defs::ProjectileDef) -> Vec2 {
    let width = if def.wide { 1.6 } else { 1.0 };
    BULLET_HALF * Vec2::new(width, 1.0) * (def.size / 8.0)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_bullets(
    mut commands: Commands,
    time: Res<Time>,
    mut env: ShotEnv,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: Option<ResMut<crate::terrain::TerrainDirty>>,
    mut bridges: Option<ResMut<crate::terrain::PendingBridgeCollapse>>,
    mut collapses: Option<ResMut<crate::terrain::PendingBlockCollapse>>,
    mut ricochet_rng: Local<u32>,
    level: Option<Res<LevelData>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut booms: MessageWriter<Explosion>,
    mut noisy_booms: Option<ResMut<Messages<NoisyExplosion>>>,
    mut set: ParamSet<(
        Query<(
            Entity,
            &mut Bullet,
            &mut Transform,
            &mut Sprite,
            Option<&mut DreddSeekingState>,
            Option<&mut super::bros::macbrover::SachelPackSticky>,
            Option<&mut super::bros::broinblack::NoisyCricketState>,
            Option<&mut super::bros::brommando::BrommandoRocket>,
            Option<&mut super::bros::brommando::DrunkRocketState>,
            Option<&mut super::bros::brodell::BombardmentRocket>,
            super::bros::BroShotQuery,
        )>,
        Query<
            (
                Entity,
                &Transform,
                Option<&crate::doodads::Mook>,
                Option<&crate::doodads::PureEvil>,
            ),
            Or<(With<crate::doodads::Mook>, With<crate::doodads::PureEvil>)>,
        >,
        Query<(&mut Player, &Transform, Option<&PlayerLife>)>,
        Query<&Transform, With<ParallaxCamera>>,
    )>,
) {
    if env.cutscene.as_deref().is_some_and(|c| c.active)
        || env.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world_size = grid.world_size();
    let mut targets: Vec<Vec2> = Vec::new();
    let mut living_targets: Vec<(Entity, Vec2)> = Vec::new();
    for (e, tf, mook, evil) in &set.p1() {
        let center = tf.translation.truncate() - Vec2::new(0.0, 5.5);
        targets.push(center);
        if mook.is_none_or(|m| m.alive) && evil.is_none_or(|ev| ev.alive) {
            living_targets.push((e, center));
        }
    }
    let player_feet: Option<Vec2> = set
        .p2()
        .iter()
        .find(|(_, _, life)| life.is_none_or(|l| !l.dead))
        .map(|(_, tf, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));
    // Centre and zoom of the camera.
    let view: Option<(Vec2, f32)> = set
        .p3()
        .iter()
        .next()
        .map(|tf| (tf.translation.truncate(), tf.scale.x))
        .or(player_feet.map(|feet| (feet, 1.0)));
    let mut demolition_knocks: Vec<Vec2> = Vec::new();
    let mut newly_stuck_spears: Vec<(Entity, Vec2)> = Vec::new();
    let mut stuck_spears: Vec<(Entity, Vec2)> = Vec::new();
    for (
        entity,
        mut bullet,
        mut transform,
        mut sprite,
        mut dredd_seek,
        mut sachel,
        mut noisy_state,
        mut brommando_rocket,
        mut drunk_state,
        mut bombardment_rocket,
        (
            strike_box,
            mut shock_wave,
            mut chakram_state,
            mut dragon_pellet,
            mut boomerang_state,
            cooked_grenade,
            demolition_bomb,
            mut sticky_primary,
            mut predabro_spear,
            slime_shot,
            mut guided_shot,
            mut wall_pierce,
            tank_shell,
        ),
    ) in &mut set.p0()
    {
        if strike_box.is_some() {
            commands.entity(entity).try_despawn();
            continue;
        }
        if slime_shot.is_some() {
            let mut s_env = super::bros::seth_brondle::SlimeEnv {
                commands: &mut commands,
                grid: &mut grid,
                terrain_hp: terrain_hp.as_deref_mut(),
                dirty: dirty.as_deref_mut(),
                bridges: bridges.as_deref_mut(),
                collapses: collapses.as_deref_mut(),
                level: level.as_deref(),
                sfx: sfx.as_deref_mut(),
                vfx: vfx.as_deref_mut(),
            };
            if super::bros::seth_brondle::step_slime_shot(
                &mut bullet,
                &mut transform,
                &mut sprite,
                &mut s_env,
                world_size,
                dt,
            ) == super::bros::ShotOutcome::Despawn
            {
                commands.entity(entity).try_despawn();
            }
            continue;
        }
        if demolition_bomb.is_some() {
            let detonate_now = env.buffs.as_deref().is_some_and(|b| {
                b.demolition_bro.detonate && b.demolition_bro.bomb == Some(entity)
            });
            let (outcome, exploded_at) = super::bros::demolition_bro::step_bomb(
                &mut commands,
                &mut bullet,
                &mut transform,
                &grid,
                world_size,
                view,
                detonate_now,
                &mut booms,
                &mut sfx,
                &mut vfx,
                dt,
            );
            if outcome != super::bros::ShotOutcome::Keep {
                if let Some(b) = env.buffs.as_deref_mut()
                    && (b.demolition_bro.bomb == Some(entity) || detonate_now)
                {
                    b.demolition_bro.bomb = None;
                    b.demolition_bro.detonate = false;
                }
                if let Some(boom_pos) = exploded_at {
                    demolition_knocks.push(boom_pos);
                }
                commands.entity(entity).try_despawn();
            }
            continue;
        }
        if cooked_grenade.is_some() {
            let (outcome, panic) = super::bros::broddock::step_cooked_grenade(
                &mut bullet,
                &mut transform,
                &mut sprite,
                &grid,
                world_size,
                &mut booms,
                &mut sfx,
                &mut vfx,
                dt,
            );
            match outcome {
                super::bros::ShotOutcome::Keep => {
                    if panic {
                        warn_of_grenade(&mut env.panics, transform.translation.truncate());
                    }
                }
                super::bros::ShotOutcome::Despawn | super::bros::ShotOutcome::Caught => {
                    commands.entity(entity).try_despawn();
                }
            }
            continue;
        }
        if let Some(cs) = chakram_state.as_deref_mut() {
            // `Xebro.Death` / `OnDisable` (`Xebro.cs:62-75, 588-599`): kill active
            // Chakram when Xebro dies or is swapped out (`chakram_out == false`).
            let owner_feet = if env.buffs.as_deref().is_some_and(|b| !b.xebro.chakram_out) {
                None
            } else {
                player_feet
            };
            match super::bros::xebro::step_chakram(
                &mut bullet,
                cs,
                &mut transform,
                &mut sprite,
                &grid,
                owner_feet,
                world_size,
                &mut sfx,
                &mut vfx,
                dt,
            ) {
                super::bros::ShotOutcome::Keep => {
                    if cs.hidden_for <= 0.0 {
                        emit_panic(
                            &mut env.panics,
                            transform.translation.truncate(),
                            Vec2::splat(super::bros::xebro::CHAKRAM_PANIC_RADIUS),
                            Flee::Away,
                            super::bros::xebro::CHAKRAM_PANIC_TIME,
                        );
                    }
                }
                super::bros::ShotOutcome::Despawn => {
                    commands.entity(entity).try_despawn();
                }
                super::bros::ShotOutcome::Caught => {
                    if let Some(b) = env.buffs.as_deref_mut() {
                        b.xebro.chakram_caught = true;
                    }
                    commands.entity(entity).try_despawn();
                }
            }
            continue;
        }
        if let Some(spear) = predabro_spear.as_deref_mut() {
            let mut s_env = super::bros::brodator::SpearEnv {
                commands: &mut commands,
                grid: &mut grid,
                terrain_hp: terrain_hp.as_deref_mut(),
                dirty: dirty.as_deref_mut(),
                bridges: bridges.as_deref_mut(),
                collapses: collapses.as_deref_mut(),
                level: level.as_deref(),
                sfx: sfx.as_deref_mut(),
                vfx: vfx.as_deref_mut(),
            };
            if super::bros::brodator::step_spear(
                &mut bullet,
                spear,
                &mut transform,
                &mut sprite,
                &mut s_env,
                &living_targets,
                world_size,
                dt,
            ) == super::bros::ShotOutcome::Despawn
            {
                commands.entity(entity).try_despawn();
            } else {
                if let Some(at) = spear.just_stuck_at.take() {
                    newly_stuck_spears.push((entity, at));
                }
                if spear.stuck {
                    stuck_spears.push((entity, transform.translation.truncate()));
                }
            }
            continue;
        }
        if let Some(bs) = boomerang_state.as_deref_mut() {
            let mut b_env = super::bros::bro_max::BoomerangEnv {
                commands: &mut commands,
                grid: &mut grid,
                terrain_hp: terrain_hp.as_deref_mut(),
                dirty: dirty.as_deref_mut(),
                bridges: bridges.as_deref_mut(),
                collapses: collapses.as_deref_mut(),
                level: level.as_deref(),
                sfx: sfx.as_deref_mut(),
                vfx: vfx.as_deref_mut(),
            };
            match super::bros::bro_max::step_boomerang(
                &mut bullet,
                bs,
                &mut transform,
                &mut sprite,
                &mut b_env,
                player_feet,
                dt,
            ) {
                super::bros::ShotOutcome::Keep => {}
                super::bros::ShotOutcome::Despawn => {
                    commands.entity(entity).try_despawn();
                }
                super::bros::ShotOutcome::Caught => {
                    if let Some(b) = env.buffs.as_deref_mut() {
                        b.bro_max.caught = true;
                    }
                    commands.entity(entity).try_despawn();
                }
            }
            continue;
        }
        if let (Some(sticky), Some(sp)) = (sachel.as_deref_mut(), sticky_primary.as_deref_mut()) {
            super::bros::bronnar_jensen::step_sticky_grenade(
                &mut commands,
                entity,
                &mut bullet,
                sticky,
                sp,
                &mut transform,
                &mut sprite,
                &grid,
                &mut booms,
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        if let Some(sticky) = sachel.as_deref_mut() {
            if bullet.def.class == "SachelPackSmall" {
                super::bros::burt_brommer::step_satchel(
                    &mut commands,
                    entity,
                    &mut bullet,
                    sticky,
                    &mut transform,
                    &mut sprite,
                    &grid,
                    &mut booms,
                    &mut sfx,
                    &mut vfx,
                    dt,
                );
                continue;
            }
            super::bros::macbrover::step_sachel_pack_bullet(
                &mut commands,
                entity,
                &mut bullet,
                sticky,
                &mut transform,
                &mut sprite,
                &grid,
                &mut booms,
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        bullet.life -= dt;
        bullet.anim_time += dt;
        if let Some(sw) = shock_wave.as_deref_mut() {
            if bullet.pierce_left < sw.last_pierce {
                let lost = sw.last_pierce - bullet.pierce_left;
                bullet.def.damage = (bullet.def.damage - lost).max(1);
                sw.last_pierce = bullet.pierce_left;
            }
            if sw.full_life > 0.0 {
                let alpha = ((1.0 - bullet.life / sw.full_life) * 3.0).clamp(0.0, 1.0);
                sprite.color = sprite.color.with_alpha(alpha);
            }
        }
        if bullet.hit_cooldown > 0.0 {
            bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
        }
        let def = bullet.def;
        if def.gravity > 0.0 {
            bullet.vel.y -= def.gravity * dt;
        }
        let prev = transform.translation.truncate();
        if let Some(rocket) = brommando_rocket.as_deref_mut() {
            super::bros::brommando::step_primary_rocket(&bullet, rocket, prev, &mut vfx, dt);
        } else if let Some(drunk) = drunk_state.as_deref_mut() {
            super::bros::brommando::step_drunk_rocket(
                &mut bullet,
                drunk,
                &mut transform,
                &mut sprite,
                prev,
                &mut vfx,
                dt,
            );
        } else if let Some(bomb) = bombardment_rocket.as_deref_mut() {
            super::bros::brodell::step_bombardment_rocket(
                &bullet,
                bomb,
                &mut transform,
                &mut sprite,
                prev,
                &mut vfx,
                dt,
            );
        } else if matches!(
            def.class,
            "Rocket" | "DrunkRocket" | "RemoteRocket" | "RocketTankbro" | "RocketMassive"
        ) {
            // `Rocket.RunSmokeTrail` + smooth rocket booster acceleration!
            if def.class == "RocketMassive" {
                let sign = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
                bullet.vel.x += sign * super::bros::tank_bro_tank::CANNON_ACCEL * dt;
            } else if !matches!(def.class, "RemoteRocket" | "RocketTankbro") {
                let sign = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
                bullet.vel.x = sign * (bullet.vel.x.abs() + 360.0 * dt).min(380.0);
            }
            if def.class == "DrunkRocket" {
                // `DrunkRocket`: sinusoidal erratic vertical weave in flight
                // with a slight upward bias so staggered rockets don't nosedive
                // into flat ground right in front of Brommando.
                bullet.vel.y = (bullet.anim_time * 16.0).sin() * 62.0 + 10.0;
            }
            let prev_tick = ((bullet.anim_time - dt).max(0.0) / 0.045).floor() as i32;
            let cur_tick = (bullet.anim_time / 0.045).floor() as i32;
            if cur_tick > prev_tick {
                let back = -bullet.vel.normalize_or_zero() * 6.0;
                emit_vfx(&mut vfx, VfxEvent::RocketSmoke { pos: prev + back });
            }
        }
        if let Some(gs) = guided_shot.as_deref_mut() {
            super::bros::burt_brommer::step_guided_shot(&mut bullet, gs, prev, &living_targets, dt);
        } else if let Some(seek) = dredd_seek.as_deref_mut() {
            super::bros::dredd::step_seeking_bullet(
                &mut bullet,
                seek,
                &mut transform,
                prev,
                &targets,
                &grid,
                dt,
            );
        } else if def.class == "BulletSeeking" {
            let seek_range = if def.explode_range > 0.0 {
                220.0
            } else {
                140.0
            };
            let nearest = targets
                .iter()
                .copied()
                .filter(|t| t.distance(prev) <= seek_range)
                .min_by(|a, b| {
                    a.distance_squared(prev)
                        .partial_cmp(&b.distance_squared(prev))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            if let Some(target) = nearest {
                let speed = bullet.vel.length();
                let dir = (target - prev).normalize_or_zero();
                let desired = dir * speed;
                let k = (dt * 10.0).clamp(0.0, 1.0);
                bullet.vel = bullet.vel.lerp(desired, k);
            }
        }
        let mut next = prev + bullet.vel * dt;
        let frames = def.frames.max(1);
        let frame_idx = ((bullet.anim_time / BULLET_ANIM_RATE) as usize) % frames as usize;
        sprite.rect = Some(Rect::new(
            frame_idx as f32 * def.frame_w,
            0.0,
            (frame_idx + 1) as f32 * def.frame_w,
            def.frame_h,
        ));
        let left_facing_art = matches!(
            def.class,
            "Rocket"
                | "DrunkRocket"
                | "RemoteRocket"
                | "RocketBombardment"
                | "RocketTankbro"
                | "RocketMassive"
                | "PlasmaBullet"
                | "NoisyCricket"
                | "BroveheartSword"
                | "BroxmasSpecialKnife"
                | "BrocheteMachete"
                | "BulletPredabroShoulderCannon"
                | "BulletGuidedRobrocop"
        ) || (def.class == "BulletSeeking"
            && def.sprite.is_some_and(|s| {
                matches!(s, "special/7.rgba" | "special/26.rgba" | "special/37.rgba")
            }));
        if def.class != "RemoteRocket" && bullet.vel.x.abs() > 1.0 {
            sprite.flip_x = if left_facing_art {
                bullet.vel.x > 0.0
            } else {
                bullet.vel.x < 0.0
            };
        }
        if def.class != "RemoteRocket"
            && (tank_shell.is_some()
                || def.class == "BroxmasSpecialKnife"
                || def.class == "BulletPredabroShoulderCannon"
                || def.class == "BulletGuidedRobrocop"
                || bullet.vel.y.abs() > 40.0)
            && (tank_shell.is_some()
                || matches!(
                    def.class,
                    "BulletRambro"
                        | "BroxmasSpecialKnife"
                        | "BrocheteMachete"
                        | "RocketTankbro"
                        | "BulletPredabroShoulderCannon"
                        | "BulletGuidedRobrocop"
                ))
        {
            let ang = if bullet.vel.x >= 0.0 {
                bullet.vel.y.atan2(bullet.vel.x.max(0.01))
            } else {
                (-bullet.vel.y).atan2(-bullet.vel.x)
            };
            transform.rotation = Quat::from_rotation_z(ang);
        }
        let half = shot_half(&def);
        let bouncy = def.gravity > 0.0 && (def.bounce_x > 0.0 || def.bounce_y > 0.0);
        let mut hit_wall = false;
        let mut wall_hit_pos: Option<Vec2> = None;
        let mut wall_hit_cell: Option<(usize, usize)> = None;
        if def.affect_scenery {
            if bouncy {
                let mut nx = next.x;
                let mut ny = next.y;
                if collides_solid_centered(&grid, Vec2::new(nx, prev.y), half) {
                    bullet.vel.x = -bullet.vel.x * def.bounce_x;
                    nx = prev.x;
                }
                if collides_solid_centered(&grid, Vec2::new(nx, ny), half) {
                    bullet.vel.y = -bullet.vel.y * def.bounce_y;
                    if bullet.vel.y.abs() < 25.0 {
                        bullet.vel.y = 0.0;
                    }
                    bullet.vel.x *= def.friction;
                    ny = prev.y;
                }
                next = Vec2::new(nx, ny);
            } else {
                hit_wall = sweep_solid_centered(&grid, prev, next, half);
                if hit_wall
                    && let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(&grid, prev, next, half)
                {
                    wall_hit_pos = Some(hit_pos);
                    wall_hit_cell = Some((tx, ty));
                    let skip_same_wall = wall_pierce
                        .as_deref()
                        .is_some_and(|wp| wp.last_cell == Some((tx, ty)));
                    if !skip_same_wall
                        && def.class == "FlameBullet"
                        && matches!(grid.raw(tx as i32, ty as i32), 1 | 4 | 18 | 43)
                    {
                        commands.spawn((
                            crate::doodads::FirePatch::new(2.0, 1),
                            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE + 8.0, 0.0),
                        ));
                    }
                    if skip_same_wall {
                        // Already damaged this wall cell while penetrating it on an earlier frame.
                    } else if grid.raw(tx as i32, ty as i32) == 16 {
                        let variant =
                            crate::terrain::barrel_variant_at(&grid, level.as_deref(), tx, ty);
                        grid.cells[ty][tx] = 0;
                        grid.rolled.remove(&(tx, ty));
                        if let Some(hp) = terrain_hp.as_deref_mut()
                            && ty < hp.height
                            && tx < hp.width
                        {
                            hp.hp[ty][tx] = 0;
                        }
                        if let Some(dirty) = dirty.as_deref_mut() {
                            dirty.0 = true;
                        }
                        let (radius, fire) = match variant {
                            2 => (64.0, false),
                            1 => (48.0, true),
                            _ => (48.0, false),
                        };
                        commands.spawn((
                            BarrelExplosion {
                                timer: 0.24,
                                radius,
                                damage: crate::player::BARREL_DAMAGE,
                                fire,
                            },
                            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                        ));
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::BarrelSparks {
                                pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
                            },
                        );
                    } else if let Some(hp) = terrain_hp.as_deref_mut() {
                        let block_dmg = if def.class == "BroxmasSpecialKnife" {
                            super::bros::lee_broxmas::SPECIAL_KNIFE_BLOCK_DAMAGE
                        } else {
                            def.damage
                        };
                        match damage_terrain_cell(&mut grid, hp, tx, ty, block_dmg) {
                            CellDamageResult::Destroyed(raw) => {
                                if let Some(dirty) = dirty.as_deref_mut() {
                                    dirty.0 = true;
                                }
                                if let Some(pending) = bridges.as_deref_mut() {
                                    crate::terrain::schedule_bridge_crumble(
                                        &grid,
                                        pending,
                                        tx,
                                        ty,
                                        raw == 4,
                                    );
                                }
                                if let Some(pending) = collapses.as_deref_mut() {
                                    crate::terrain::schedule_collapse_above(
                                        &grid, pending, tx, ty, raw, 0.55,
                                    );
                                }
                                let wood = matches!(raw, 4 | 18);
                                emit_sfx(
                                    &mut sfx,
                                    if wood {
                                        Sfx::TileBreakWood
                                    } else if matches!(raw, 2 | 8 | 21) {
                                        Sfx::TileBreakStone
                                    } else {
                                        Sfx::TileBreakDirt
                                    },
                                );
                                emit_vfx(
                                    &mut vfx,
                                    VfxEvent::TileChip {
                                        pos: hit_pos,
                                        wood,
                                        count: 5,
                                    },
                                );
                            }
                            CellDamageResult::Chipped(raw) => {
                                emit_vfx(
                                    &mut vfx,
                                    VfxEvent::TileChip {
                                        pos: hit_pos,
                                        wood: matches!(raw, 4 | 18),
                                        count: 2,
                                    },
                                );
                            }
                            CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                        }
                        // Rare grazing ricochet / overlap-sphere nibble: angled
                        // or deflected bullets occasionally bite a 1-HP chip off
                        // the terrain cell directly above or below the impact,
                        // producing organic jagged Broforce tunnels.
                        *ricochet_rng = ricochet_rng
                            .wrapping_mul(1_664_525)
                            .wrapping_add(1_013_904_223 ^ (tx as u32) ^ ((ty as u32) << 8));
                        let roll = ((*ricochet_rng >> 8) as f32) / ((1u32 << 24) as f32);
                        let graze_chance = if bullet.vel.y.abs() > 28.0 {
                            0.45
                        } else {
                            0.24
                        };
                        if roll < graze_chance {
                            let go_up = if bullet.vel.y > 8.0 {
                                true
                            } else if bullet.vel.y < -8.0 {
                                false
                            } else {
                                (*ricochet_rng & 1) == 0
                            };
                            let ny = if go_up {
                                (ty + 1).min(grid.height.saturating_sub(1))
                            } else {
                                ty.saturating_sub(1)
                            };
                            if ny != ty
                                && grid.raw(tx as i32, ny as i32) != 16
                                && grid.raw(tx as i32, ny as i32) != 6
                            {
                                match damage_terrain_cell(&mut grid, hp, tx, ny, 1) {
                                    CellDamageResult::Destroyed(nraw) => {
                                        if let Some(dirty) = dirty.as_deref_mut() {
                                            dirty.0 = true;
                                        }
                                        if let Some(pending) = bridges.as_deref_mut() {
                                            crate::terrain::schedule_bridge_crumble(
                                                &grid,
                                                pending,
                                                tx,
                                                ny,
                                                nraw == 4,
                                            );
                                        }
                                        if let Some(pending) = collapses.as_deref_mut() {
                                            crate::terrain::schedule_collapse_above(
                                                &grid, pending, tx, ny, nraw, 0.45,
                                            );
                                        }
                                        emit_vfx(
                                            &mut vfx,
                                            VfxEvent::TileChip {
                                                pos: Vec2::new(tx as f32 * TILE, ny as f32 * TILE),
                                                wood: matches!(nraw, 4 | 18),
                                                count: 4,
                                            },
                                        );
                                    }
                                    CellDamageResult::Chipped(nraw) => {
                                        emit_vfx(
                                            &mut vfx,
                                            VfxEvent::TileChip {
                                                pos: Vec2::new(tx as f32 * TILE, ny as f32 * TILE),
                                                wood: matches!(nraw, 4 | 18),
                                                count: 2,
                                            },
                                        );
                                    }
                                    CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                                }
                            }
                        }
                    }
                }
            }
        }
        // `NoisyCricket.RunBeam` + `RunCricketEffects`: lay down vibrating 16x8
        // cyan sine-wave beam segments every 16 px with progressively longer
        // linger (`puffLife += 0.05; frameRate = puffLife / 8`) + blue sparks.
        if let Some(ns) = noisy_state.as_deref_mut() {
            super::bros::broinblack::step_noisy_cricket_beam(
                &bullet,
                ns,
                wall_hit_pos.unwrap_or(next),
                &mut vfx,
                dt,
            );
        } else if matches!(def.class, "PlasmaBullet" | "BulletPredabroShoulderCannon") {
            emit_vfx(&mut vfx, VfxEvent::PlasmaTrail { pos: next });
        }
        // `BulletGuidedRobrocop` (`isBroGummerBullet = true`) & `BulletSnakeBroskin`
        // (`maxWallPenetrations = 1`): penetrate walls after applying block damage.
        if hit_wall && guided_shot.is_some() {
            hit_wall = false;
            if let Some(hpos) = wall_hit_pos {
                emit_vfx(&mut vfx, VfxEvent::ElectricSparks { pos: hpos });
            }
        } else if hit_wall && let Some(wp) = wall_pierce.as_deref_mut() {
            if wall_hit_cell == wp.last_cell {
                hit_wall = false;
            } else if wp.left > 0 {
                wp.left -= 1;
                wp.last_cell = wall_hit_cell;
                hit_wall = false;
            }
        }
        // `DreddBullet.HitWalls`: ricochet Bro Dredd's Lawgiver rounds up to
        // `maxBounceCount = 2` times off non-barrel walls after `0.066 s`.
        if hit_wall
            && let (Some(seek), Some(hpos), Some(hcell)) =
                (dredd_seek.as_deref_mut(), wall_hit_pos, wall_hit_cell)
            && let Some(bounced) = super::bros::dredd::try_ricochet_bullet(
                &mut bullet,
                seek,
                &grid,
                prev,
                hpos,
                hcell,
                half,
            )
        {
            hit_wall = false;
            next = bounced;
            emit_vfx(&mut vfx, VfxEvent::PlasmaTrail { pos: hpos });
        }
        if let Some(dp) = dragon_pellet.as_deref_mut()
            && def.class == "FlameShotgunProjectile"
        {
            // `FlameShotgunProjectile.Update` (`FlameShotgunProjectile.cs:20-26`):
            // emit a flame puff at `(X, Y + 6)` every `> 8 px` traveled.
            dp.puff_dist += (next - prev).length();
            if dp.puff_dist > super::bros::toll_broad::PUFF_DISTANCE {
                dp.puff_dist -= super::bros::toll_broad::PUFF_DISTANCE;
                emit_vfx(
                    &mut vfx,
                    VfxEvent::FlamePuff {
                        pos: next + Vec2::new(0.0, 6.0),
                    },
                );
            }
        }
        transform.translation.x = next.x;
        transform.translation.y = next.y;
        let is_bombardment = bombardment_rocket.is_some();
        let no_left_top_cull =
            is_bombardment || tank_shell.is_some() || def.class == "RocketMassive";
        let out_of_bounds = if no_left_top_cull {
            next.y < -64.0 || next.x > world_size.x + 128.0
        } else {
            next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y
        };
        if bullet.life <= 0.0 || out_of_bounds || hit_wall {
            if !out_of_bounds && def.class == "RocketTankbro" {
                let impact = wall_hit_pos.unwrap_or(next);
                super::bros::tank_bro::spawn_bazooka_blast(
                    &mut commands,
                    impact,
                    &mut sfx,
                    &mut vfx,
                    &mut env.shake,
                    &mut env.flash,
                );
            } else if def.explode_range > 0.0 && !out_of_bounds {
                let impact = wall_hit_pos.unwrap_or(next);
                let boom = Explosion {
                    pos: impact,
                    radius: def.explode_range,
                    damage: def.damage.max(1),
                };
                if def.class == "NoisyCricket"
                    && let Some(nb) = noisy_booms.as_deref_mut()
                {
                    nb.write(NoisyExplosion(boom));
                } else {
                    booms.write(boom);
                }
                if is_bombardment {
                    super::bros::brodell::on_bombardment_impact(&mut commands, impact, &mut vfx);
                }
            }
            if !out_of_bounds {
                let at = match (wall_hit_pos, wall_hit_cell) {
                    (Some(hit), Some(cell)) if hit_wall => ring_at_wall(prev, hit, cell),
                    _ => next,
                };
                emit_shot_end(&mut vfx, def.class, at);
            }
            commands.entity(entity).try_despawn();
        }
    }
    // `PredabroSpear.DestroyNearBySpears` (`PredabroSpear.cs:54-68`):
    // when a spear sticks, despawn other stuck spears within 9 px.
    if !newly_stuck_spears.is_empty() {
        let r2 = super::bros::brodator::SPEAR_NEARBY_DESTROY_RADIUS
            * super::bros::brodator::SPEAR_NEARBY_DESTROY_RADIUS;
        let mut despawned_spears: Vec<Entity> = Vec::new();
        for &(new_e, around) in &newly_stuck_spears {
            if despawned_spears.contains(&new_e) {
                continue;
            }
            for &(other_e, opos) in &stuck_spears {
                if other_e != new_e
                    && !despawned_spears.contains(&other_e)
                    && opos.distance_squared(around) <= r2
                {
                    despawned_spears.push(other_e);
                    commands.entity(other_e).try_despawn();
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::ProjectilePop {
                            pos: opos,
                            large: false,
                        },
                    );
                }
            }
        }
    }
    if !demolition_knocks.is_empty()
        && let Ok((mut player, ptf, life)) = set.p2().single_mut()
        && !life.is_some_and(|l| l.dead)
    {
        let pcenter = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y - 8.0);
        let is_demo = env.active_bro.as_deref().is_some_and(|a| a.0.id == 36);
        for boom_pos in demolition_knocks {
            let delta = pcenter - boom_pos;
            if delta.length() <= super::bros::demolition_bro::BOMB_SELF_KNOCK_RADIUS {
                let push_x = if delta.x.abs() > 1.0 {
                    delta.x.signum() * super::bros::demolition_bro::BOMB_SELF_KNOCK_X
                } else {
                    0.0
                };
                let dv = Vec2::new(push_x, super::bros::demolition_bro::BOMB_SELF_KNOCK_Y);
                if is_demo && let Some(b) = env.buffs.as_deref_mut() {
                    super::bros::demolition_bro::apply_knock(&mut player, b, dv);
                } else {
                    player.vel += dv;
                    player.grounded = false;
                }
            }
        }
    }
}
