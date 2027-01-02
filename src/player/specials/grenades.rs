use crate::assets::bro_defs;
use crate::audio::{Sfx, Turns, Voices, emit_sfx};
use crate::block_fires::Ignition;
use crate::cutscene::CutsceneState;
use crate::doodads::{BlindPulse, GAS_GRENADE, MookKind, burst_gas, feet_of, unit_in_reach};
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::*;
use super::*;

fn cluster_child_def(
    parent_def: bro_defs::SpecialDef,
    child: ClusterChild,
) -> (bro_defs::SpecialDef, bool) {
    match child {
        ClusterChild::MolotovFire => (
            bro_defs::SpecialDef {
                class: "GrenadeMolotovFire",
                damage: 1,
                range: 48.0,
                ..parent_def
            },
            true,
        ),
        ClusterChild::Shrapnel => (
            bro_defs::SpecialDef {
                class: "GrenadeSmall",
                damage: 25,
                range: 25.0,
                ..parent_def
            },
            false,
        ),
    }
}

fn spawn_molotov_children(
    commands: &mut Commands,
    pos: Vec2,
    parent_def: bro_defs::SpecialDef,
    sprite: &Sprite,
    (parent, owner): (Entity, PlayerSlot),
    elapsed: f32,
) {
    let mut seed = (parent.to_bits() as u32) ^ 0x4D4F_4C4F_u32 ^ elapsed.to_bits();
    let mut next_unit = || -> f32 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) as f32) / ((1u32 << 24) as f32)
    };
    let (child_def, _) = cluster_child_def(parent_def, ClusterChild::MolotovFire);
    let base_angle = 0.3 - next_unit() * 0.5;
    let spawn_pos = Vec2::new(pos.x, pos.y + 2.0);
    // `GrenadeMolotov.Death` (`GrenadeMolotov.cs:54-65`): 4 `GrenadeMolotovFire`
    // children at `base + (0, 0.8 + rand*0.2, 1.6 + rand*0.2, 2.4 + rand*0.2)`
    // with speed `210..260`.
    for (i, offset) in [0.0_f32, 0.8, 1.6, 2.4].into_iter().enumerate() {
        let jitter = if i == 0 { 0.0 } else { next_unit() * 0.2 };
        let ang = base_angle + offset + jitter;
        let speed = 210.0 + next_unit() * 50.0;
        let vel = Vec2::new(ang.cos(), ang.sin()) * speed;
        commands.spawn((
            Grenade {
                vel,
                life: GRENADE_LIFE,
                spin: 10.0,
                def: child_def,
                stuck: false,
            },
            owner,
            MolotovFire::default(),
            sprite.clone(),
            Transform::from_xyz(spawn_pos.x, spawn_pos.y, Z_BULLET - 0.2),
        ));
    }
}

fn spawn_cluster_wave_children(
    commands: &mut Commands,
    pos: Vec2,
    parent_def: bro_defs::SpecialDef,
    sprite: &Sprite,
    waves: ClusterWaves,
    (parent, owner): (Entity, PlayerSlot),
    elapsed: f32,
) {
    let mut seed = (parent.to_bits() as u32)
        ^ (waves.left as u32).wrapping_mul(0x9E37_79B9)
        ^ elapsed.to_bits();
    let mut next_unit = || -> f32 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) as f32) / ((1u32 << 24) as f32)
    };
    let base_angle = std::f32::consts::FRAC_PI_2;
    let angles = [
        base_angle - 0.1 + next_unit() * 0.2,
        base_angle - 0.2 - next_unit() * 0.3,
        base_angle + 0.2 + next_unit() * 0.3,
    ];
    let (child_def, is_molotov) = cluster_child_def(parent_def, waves.child);
    for ang in angles {
        let speed = 200.0 + (40.0 + next_unit() * 75.0) * waves.force_m;
        let vel = Vec2::new(ang.cos(), ang.sin()) * speed;
        let child_entity = commands
            .spawn((
                Grenade {
                    vel,
                    life: GRENADE_LIFE,
                    spin: 10.0,
                    def: child_def,
                    stuck: false,
                },
                owner,
                sprite.clone(),
                Transform::from_xyz(pos.x, pos.y, Z_BULLET - 0.2),
            ))
            .id();
        if is_molotov {
            commands.entity(child_entity).insert(MolotovFire::default());
        }
    }
}

/// `Grenade.Launch` (`Grenade.cs:214-285`): a grenade that starts inside a wall
/// moves back out of it and loses part of its speed. The original runs both
/// direction checks in a row, so a throw to the right is turned around twice.
pub(crate) fn launch_out_of_wall(grid: &TerrainGrid, mut pos: Vec2, mut vel: Vec2) -> (Vec2, Vec2) {
    let inside = |p: Vec2| collides_solid_centered(grid, p, GRENADE_HALF);
    if !inside(pos) {
        return (pos, vel);
    }
    for dir in [1.0, -1.0] {
        if vel.x * dir <= 0.0 {
            continue;
        }
        let back = pos - Vec2::new(8.0 * dir, 0.0);
        if inside(back) {
            let step = pos + vel * 0.03;
            if !inside(step) {
                pos = step;
            }
        } else {
            // `Map.ConstrainToBlocks`: stop flush against the wall.
            let (mut free, mut blocked) = (back, pos);
            for _ in 0..6 {
                let mid = free.midpoint(blocked);
                if inside(mid) {
                    blocked = mid;
                } else {
                    free = mid;
                }
            }
            pos = free;
        }
        vel.x *= -0.6;
    }
    (pos, vel)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_grenades(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    (mut booms, mut grenades): (
        MessageWriter<Explosion>,
        Option<ResMut<Messages<GrenadeBlast>>>,
    ),
    mut blinds: Option<ResMut<Messages<BlindPulse>>>,
    mut panics: Option<ResMut<Messages<PanicPulse>>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    (bros, mut voices): (Bros, Option<ResMut<Voices>>),
    vfx_sprites: Option<Res<crate::vfx::VfxSprites>>,
    mut q: Query<
        (
            Entity,
            &mut Grenade,
            &mut Transform,
            &mut Sprite,
            Option<&mut crate::player::bros::macbrover::TurkeyLure>,
            Option<&crate::player::bros::broracus::FlameWaveGrenade>,
            Option<&mut crate::player::bros::rambro::RambroFragGrenade>,
            Option<&mut crate::player::bros::brodell::AirstrikeBeacon>,
            Option<&mut crate::player::bros::brohard::FlashBangGrenade>,
            Option<&crate::player::bros::snake::SnakeHoloGrenade>,
            crate::player::bros::BroGrenadeQuery,
            Option<&PlayerSlot>,
        ),
        (
            Without<crate::player::bros::broracus::FlameWaveCloud>,
            Without<crate::player::bros::brohard::FlashBangCloud>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::EvilGrenade>,
        ),
    >,
    mut mooks: Query<
        (
            Entity,
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<Grenade>,
            Without<crate::player::bros::broracus::FlameWaveCloud>,
        ),
    >,
    mut grid_waves: Query<
        (
            Entity,
            Option<&mut crate::player::bros::broracus::FlameWaveCloud>,
            Option<&mut crate::player::bros::brohard::FlashBangCloud>,
        ),
        (Without<Grenade>, Without<crate::doodads::Mook>),
    >,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world = grid.world_size();
    let mut turns = Turns::start(&sfx);
    for (
        entity,
        mut g,
        mut tf,
        mut sprite,
        mut turkey,
        flame_wave_tag,
        mut rambro_frag,
        mut airstrike_beacon,
        mut flashbang_gren,
        snake_holo_tag,
        (
            mut cluster_waves,
            mut molotov_fire,
            freeze_bomb,
            swarm_sticky,
            mut sticky_unit,
            holy_water_vial,
            martini_shard,
            tank_beacon,
        ),
        slot,
    ) in &mut q
    {
        let owner = slot_of(slot);
        turns.pass(&sfx, &mut voices, owner);
        let sprites = bros.sprites(owner);
        // `SachelPackTurkey` is a `Projectile`: it sticks to the wall instead.
        if g.is_added() && turkey.is_none() {
            let (pos, vel) = launch_out_of_wall(&grid, tf.translation.truncate(), g.vel);
            tf.translation.x = pos.x;
            tf.translation.y = pos.y;
            g.vel = vel;
        }
        // `SachelPackTurkey` has no warning, it attracts the enemies.
        if turkey.is_none() && g.life < 0.5 {
            warn_of_grenade(&mut panics, tf.translation.truncate());
        }
        if snake_holo_tag.is_some() {
            crate::player::bros::snake::step_holo_grenade(
                &mut commands,
                entity,
                &mut g,
                &mut tf,
                &mut sprite,
                &grid,
                (owner, sprites),
                vfx_sprites.as_deref(),
                &mut sfx,
                dt,
            );
            continue;
        }
        if let Some(fb_gren) = flashbang_gren.as_deref_mut() {
            crate::player::bros::brohard::step_flashbang_grenade(
                &mut commands,
                entity,
                &mut g,
                fb_gren,
                &mut tf,
                &mut sprite,
                &grid,
                sprites,
                vfx_sprites.as_deref(),
                &mut mooks,
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        if let Some(beacon) = airstrike_beacon.as_deref_mut() {
            crate::player::bros::brodell::step_airstrike_beacon(
                &mut commands,
                entity,
                &mut g,
                beacon,
                &mut tf,
                &mut sprite,
                &grid,
                sprites,
                vfx_sprites.as_deref(),
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        if let Some(frag) = rambro_frag.as_deref_mut() {
            crate::player::bros::rambro::step_frag_grenade(
                &mut commands,
                entity,
                &mut g,
                frag,
                &mut tf,
                &mut sprite,
                &grid,
                sprites,
                vfx_sprites.as_deref(),
                &mut mooks,
                (&mut booms, &mut grenades),
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        if let Some(lure) = turkey.as_deref_mut() {
            crate::player::bros::macbrover::step_turkey_grenade(
                &mut commands,
                entity,
                &mut g,
                lure,
                &mut tf,
                &mut sprite,
                &grid,
                &mut booms,
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        let def = g.def;
        let prev = tf.translation.truncate();
        let mut next = prev;
        let mut detonate = false;
        // `GrenadeMolotov.RunMovement` (`GrenadeMolotov.cs:70-79`): detonate on
        // any living enemy unit within 24 px before running normal movement.
        if !g.stuck && def.class == "GrenadeMolotov" {
            let hit_unit = mooks.iter().any(|(_, mook, _, mtf)| {
                if !mook.alive {
                    return false;
                }
                let mcenter = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                mcenter.distance_squared(prev) <= 24.0 * 24.0
            });
            if hit_unit {
                crate::player::bros::spawn_strike(
                    &mut commands,
                    "molotov_contact",
                    prev,
                    Vec2::splat(24.0),
                    1,
                    16,
                    Vec2::ZERO,
                );
                detonate = true;
            }
        }
        // `Grenade.BounceOffEnemies`, which is the end of this one (`GrenadeTearGas.Bounce`).
        // `bounceOffEnemies` of the holy water is off.
        if def.class == "GrenadeTearGas" && holy_water_vial.is_none() && g.vel.y < -120.0 {
            const DAMAGE: i32 = 4;
            const LIFT: f32 = 30.0;
            const SIZE: f32 = 3.0;
            let (probe, reach) = (prev + Vec2::Y * 2.0, Vec2::splat(SIZE));
            let is_hit = mooks.iter().any(|(_, mook, extra, mtf)| {
                let kind = extra.map_or(MookKind::Regular, |extra| extra.kind);
                let feet = feet_of(mtf, kind.frame_dims().2);
                mook.alive && unit_in_reach(probe, reach, feet, kind.unit_size())
            });
            if is_hit {
                let force = Vec2::new(g.vel.x, LIFT);
                let tag = GAS_GRENADE;
                crate::player::bros::spawn_strike(
                    &mut commands,
                    tag,
                    probe,
                    reach,
                    DAMAGE,
                    1,
                    force,
                );
                let pos = prev - Vec2::Y * SIZE * 0.5;
                emit_vfx(&mut vfx, VfxEvent::ProjectilePop { pos, large: false });
                detonate = true;
            }
        }
        // `GrenadeSticky` unit-tracking & terrain-support check (`GrenadeSticky.cs:38-168`).
        let mut attached_to_unit = false;
        if def.class == "GrenadeSticky" {
            if let Some(su) = sticky_unit.as_deref_mut()
                && let Some((target, offset)) = su.target
            {
                if let Ok((_, mook, _, mtf)) = mooks.get_mut(target)
                    && mook.alive
                {
                    next = mtf.translation.truncate() + offset;
                    g.vel = Vec2::ZERO;
                    g.spin = 0.0;
                    attached_to_unit = true;
                } else {
                    su.target = None;
                    su.sticky_to_units = false;
                }
            } else if g.stuck {
                // `GrenadeSticky.CheckStuck` (`GrenadeSticky.cs:54-95`): probes
                // `±size` with radius `size` (total reach `2 * size`) and unsticks
                // if supporting terrain was destroyed.
                if !collides_solid_centered(&grid, prev, GRENADE_HALF * 2.0) {
                    g.stuck = false;
                } else {
                    g.vel = Vec2::ZERO;
                    g.spin = 0.0;
                }
            }
        }
        if !g.stuck && !attached_to_unit && !detonate {
            let grav = if holy_water_vial.is_some() {
                crate::player::bros::broffy::VIAL_GRAVITY
            } else if def.class == "GrenadeSticky" {
                crate::player::bros::broney_ross::STICKY_GRAVITY
            } else {
                GRAVITY
            };
            g.vel.y -= grav * dt;
            next = prev + g.vel * dt;
            let hit_x = collides_solid_centered(&grid, Vec2::new(next.x, prev.y), GRENADE_HALF);
            if holy_water_vial.is_some() {
                // `GrenadeTearGas.Bounce` (`GrenadeTearGas.cs:21-33`) with
                // `bounceOffWallsAndCeilings = 1`: bounce off walls & ceilings,
                // shatter on the first floor contact (`hit_y && vel.y <= 0`).
                if hit_x {
                    g.vel.x *= -0.6;
                    g.vel.y *= 0.8;
                    next.x = prev.x;
                    emit_sfx(&mut sfx, Sfx::GrenadeBounce);
                }
                let hit_y = collides_solid_centered(&grid, Vec2::new(next.x, next.y), GRENADE_HALF);
                if hit_y {
                    next.y = prev.y;
                    if g.vel.y > 0.0 {
                        g.vel.y *= -0.4;
                        g.vel.x *= 0.8;
                        emit_sfx(&mut sfx, Sfx::GrenadeBounce);
                    } else {
                        detonate = true;
                    }
                }
            } else {
                match def.class {
                    "GrenadeSticky" => {
                        let hit_y =
                            collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                        if hit_x || hit_y {
                            // Snap flush against the struck surface (`Map.ConstrainToBlocks`).
                            let mut lo = 0.0_f32;
                            let mut hi = 1.0_f32;
                            for _ in 0..4 {
                                let mid = 0.5 * (lo + hi);
                                let probe = prev.lerp(next, mid);
                                if collides_solid_centered(&grid, probe, GRENADE_HALF) {
                                    hi = mid;
                                } else {
                                    lo = mid;
                                }
                            }
                            g.stuck = true;
                            g.vel = Vec2::ZERO;
                            g.spin = 0.0;
                            next = prev.lerp(next, lo);
                            let fuse = 1.0
                                + 0.25 * swarm_sticky.map(|s| f32::from(s.index)).unwrap_or(0.0);
                            if g.life > fuse {
                                g.life = fuse;
                            }
                            emit_sfx(&mut sfx, Sfx::TileBreakWood);
                        }
                    }
                    "GrenadeMolotov" | "GrenadeMolotovFire" | "GrenadeSmall" => {
                        let hit_y =
                            collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                        if hit_x {
                            next.x = prev.x;
                        }
                        if hit_y {
                            next.y = prev.y;
                        }
                        if hit_x || hit_y {
                            detonate = true;
                        }
                    }
                    _ if molotov_fire.is_some()
                        || freeze_bomb.is_some()
                        || martini_shard.is_some()
                        || def.class == "GrenadeTearGas" =>
                    {
                        let hit_y =
                            collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                        if hit_x {
                            next.x = prev.x;
                        }
                        if hit_y {
                            next.y = prev.y;
                        }
                        if hit_x || hit_y {
                            detonate = true;
                        }
                    }
                    _ => {
                        let mut bounced = false;
                        if hit_x {
                            g.vel.x = -g.vel.x * 0.4;
                            next.x = prev.x;
                            bounced = g.vel.x.abs() > 15.0;
                        }
                        let hit_y =
                            collides_solid_centered(&grid, Vec2::new(next.x, next.y), GRENADE_HALF);
                        if hit_y {
                            let impact_vy = g.vel.y.abs();
                            g.vel.y = -g.vel.y * 0.4;
                            if def.class == "SachelPackTurkey" {
                                g.vel.x *= 0.65;
                                if g.vel.y.abs() < 25.0 {
                                    g.vel.y = 0.0;
                                }
                            } else if tank_beacon.is_some() {
                                // `GrenadeAirstrike.prefab` (`callInTank = 1`): `frictionM = 0.6`.
                                g.vel.x *= 0.6;
                                if g.vel.y.abs() < 25.0 {
                                    g.vel.y = 0.0;
                                    g.vel.x *= 0.5;
                                }
                            }
                            next.y = prev.y;
                            if impact_vy > 30.0 {
                                bounced = true;
                            }
                        }
                        if bounced {
                            emit_sfx(&mut sfx, Sfx::GrenadeBounce);
                        }
                    }
                }
            }
        }
        // `GrenadeSticky.TryStickToUnit` (`GrenadeSticky.cs:128-162`): stick to
        // a living Mook on contact, clamp fuse to `1 + 0.25 * index`, and panic it.
        if def.class == "GrenadeSticky"
            && !g.stuck
            && !attached_to_unit
            && !detonate
            && sticky_unit.as_deref().is_none_or(|su| su.sticky_to_units)
        {
            for (me, mook, extra, mtf) in mooks.iter_mut() {
                if !mook.alive {
                    continue;
                }
                let mcenter = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                if (next.x - mcenter.x).abs() <= 8.0 && (next.y - mcenter.y).abs() <= 12.0 {
                    let fuse = 1.0 + 0.25 * swarm_sticky.map(|s| f32::from(s.index)).unwrap_or(0.0);
                    if g.life > fuse {
                        g.life = fuse;
                    }
                    let panic_dir = if g.vel.x.abs() > 1.0 {
                        g.vel.x.signum()
                    } else {
                        1.0
                    };
                    if let Some(mut ex) = extra {
                        ex.mind.panic(false);
                        ex.panic = ex.panic.max(g.life + 0.2);
                        ex.panic_dir = panic_dir;
                    }
                    let offset = next - mtf.translation.truncate();
                    if let Some(su) = sticky_unit.as_deref_mut() {
                        su.target = Some((me, offset));
                    } else {
                        commands.entity(entity).insert(
                            crate::player::bros::broney_ross::StickyUnit {
                                target: Some((me, offset)),
                                sticky_to_units: true,
                            },
                        );
                    }
                    g.vel = Vec2::ZERO;
                    g.spin = 0.0;
                    emit_sfx(&mut sfx, Sfx::TileBreakWood);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::AlertBubble {
                            pos: mtf.translation.truncate() + Vec2::new(0.0, 14.0),
                        },
                    );
                    break;
                }
            }
        }
        g.life -= dt;
        if let Some(fire) = molotov_fire.as_deref_mut()
            && g.life > 0.0
            && !detonate
        {
            // `GrenadeMolotovFire.Update`.
            fire.clock += dt;
            if fire.clock > 0.0334 {
                fire.clock -= 0.01667;
                fire.flames += 1;
                emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: next });
                if fire.flames % 4 == 0 {
                    let (tag, half) = ("molotov_fire", Vec2::splat(16.0));
                    crate::player::bros::spawn_strike(&mut commands, tag, next, half, 1, 16, g.vel);
                    commands.spawn(Ignition::Lick(4).at(next));
                } else if fire.flames % 4 == 2 {
                    commands.spawn(Ignition::Lick(2).at(next));
                }
            }
        }
        // Animate multi-frame thrown specials (e.g. `TURKEY` 32×32×4, `HologramGrenade` 16×16×2).
        if def.frames > 1 {
            let f = (((GRENADE_LIFE - g.life).abs() / 0.12) as u32) % def.frames;
            sprite.rect = Some(Rect::new(
                f as f32 * def.frame_w,
                0.0,
                (f + 1) as f32 * def.frame_w,
                def.frame_h,
            ));
        }
        let out =
            next.x < -32.0 || next.y < -64.0 || next.x > world.x + 32.0 || next.y > world.y + 64.0;
        if g.life <= 0.0 || out || detonate {
            if !out && let Some(waves) = cluster_waves.as_deref_mut() {
                // Multi-wave `GrenadeCluster.Death` (`GrenadeCluster.cs:18-41`):
                // throws 3 children per wave (`PI/2 + (±0.1, -0.2..-0.5, +0.2..+0.5)`),
                // `force_m *= 1.6` and `life += delay` until the final wave ends with
                // the normal explosion.
                waves.left = waves.left.saturating_sub(1);
                let final_wave = waves.left == 0;
                if final_wave {
                    let boom = Explosion {
                        pos: next,
                        radius: def.range,
                        damage: def.damage,
                        ..default()
                    };
                    blow_up_grenade(&mut booms, &mut grenades, boom, GRENADE_LIFT);
                } else {
                    g.life += waves.delay;
                    waves.force_m *= 1.6;
                    emit_sfx(&mut sfx, Sfx::Explosion);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::Explosion {
                            pos: next,
                            radius: 16.0,
                        },
                    );
                }
                spawn_cluster_wave_children(
                    &mut commands,
                    next,
                    def,
                    &sprite,
                    *waves,
                    (entity, owner),
                    time.elapsed_secs(),
                );
                if !final_wave {
                    tf.translation.x = next.x;
                    tf.translation.y = next.y;
                    if !g.stuck {
                        tf.rotate_z(g.spin * dt);
                    }
                    continue;
                }
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && molotov_fire.is_some() {
                // `GrenadeMolotovFire.Death` (`GrenadeMolotovFire.cs:16-25, 48-55`):
                // 1 fire damage in radius 24, burns ground in radius 15, fire puffs + SFX.
                crate::player::bros::spawn_strike(
                    &mut commands,
                    "molotov_fire",
                    next,
                    Vec2::splat(24.0),
                    1,
                    16,
                    g.vel,
                );
                commands.spawn(Ignition::Rays(15.0).at(next));
                for offset in [
                    Vec2::new(-8.0, 4.0),
                    Vec2::new(0.0, 8.0),
                    Vec2::new(8.0, 4.0),
                ] {
                    emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: next + offset });
                }
                emit_sfx(&mut sfx, Sfx::Flame);
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && def.class == "GrenadeMolotov" {
                // `GrenadeMolotov.Death` + `MakeEffects` (`GrenadeMolotov.cs:8-68`):
                // 3 fire damage in radius 12, burn ground in radius `def.range` (64),
                // fire/smoke/shrapnel VFX + 0.2 shake, then 4 `MolotovFire` children.
                crate::player::bros::spawn_strike(
                    &mut commands,
                    "molotov",
                    next,
                    Vec2::splat(12.0),
                    3,
                    16,
                    Vec2::ZERO,
                );
                let burn_range = if def.range > 0.0 { def.range } else { 64.0 };
                commands.spawn(Ignition::Rays(burn_range).at(next));
                let fx_r = burn_range * 0.25;
                for offset in [
                    Vec2::new(-fx_r, 4.0),
                    Vec2::new(-fx_r * 0.5, 10.0),
                    Vec2::new(0.0, 6.0),
                    Vec2::new(fx_r * 0.5, 10.0),
                    Vec2::new(fx_r, 4.0),
                    Vec2::new(0.0, 14.0),
                ] {
                    emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: next + offset });
                }
                for offset in [
                    Vec2::new(-fx_r * 0.7, 12.0),
                    Vec2::new(0.0, 16.0),
                    Vec2::new(fx_r * 0.7, 12.0),
                ] {
                    emit_vfx(&mut vfx, VfxEvent::RocketSmoke { pos: next + offset });
                }
                emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos: next });
                if let Some(sh) = shake.as_deref_mut() {
                    sh.add(0.2);
                }
                emit_sfx(&mut sfx, Sfx::Flame);
                spawn_molotov_children(
                    &mut commands,
                    next,
                    def,
                    &sprite,
                    (entity, owner),
                    time.elapsed_secs(),
                );
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && holy_water_vial.is_some() {
                // `GrenadeTearGas.Death` + `MakeEffects` (`GrenadeTearGas.cs:38-59`):
                // shatters into a `HolyWaterExplosion` floor puddle without damaging
                // normal Mooks or terrain.
                crate::player::bros::flame_wall::spawn_flame_wall(
                    &mut commands,
                    &crate::player::bros::flame_wall::HOLY_WATER,
                    owner,
                    next + Vec2::new(0.0, 1.0),
                    crate::player::bros::flame_wall::WallDir::Any,
                );
                emit_sfx(&mut sfx, Sfx::HolyWaterSmash);
                emit_vfx(&mut vfx, VfxEvent::WhitePop { pos: next });
                emit_vfx(&mut vfx, VfxEvent::ElectricSparks { pos: next });
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && martini_shard.is_some() {
                // `MartiniGlass.Death` + `MakeEffects` (`MartiniGlass.cs:16-26`):
                // shatters into harmless glass shards without damaging units or terrain.
                emit_sfx(&mut sfx, Sfx::TileBreakStone);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::TileChip {
                        pos: next,
                        wood: false,
                        count: 6,
                    },
                );
                emit_vfx(&mut vfx, VfxEvent::WhitePop { pos: next });
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && def.class == "GrenadeTearGas" {
                burst_gas(&mut commands, next, &mut sfx, &mut vfx);
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && freeze_bomb.is_some() {
                // `FlashBang.MakeEffects` (`FlashBang.cs:13-21`) for Demolition Bro's
                // `DemolitionBroFreezeBomb` (`FreezeExplosion` prefab): spawns `FREEZE_CLOUD`
                // without damaging units or terrain.
                crate::player::bros::flame_wall::spawn_flame_wall(
                    &mut commands,
                    &crate::player::bros::flame_wall::FREEZE_CLOUD,
                    owner,
                    next + Vec2::new(0.0, 1.0),
                    crate::player::bros::flame_wall::WallDir::Any,
                );
                if let Some(sh) = shake.as_deref_mut() {
                    sh.add(0.4);
                }
                emit_sfx(&mut sfx, Sfx::AirFreeze);
                emit_vfx(&mut vfx, VfxEvent::FreezeSpreadPuff { pos: next });
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && tank_beacon.is_some() {
                // `GrenadeAirstrike.Death` (`callInTank = true`, `GrenadeAirstrike.cs:23-26, 65-163`):
                // spawns `TankBroTank` on the lowest equal-height pair of 5 columns,
                // emits pink smoke plumes without damaging terrain or spawning rockets.
                let dir = if g.vel.x < 0.0 { -1.0 } else { 1.0 };
                crate::player::bros::tank_bro_tank::spawn_call_in_tank(
                    &mut commands,
                    &grid,
                    next,
                    dir,
                    (owner, sprites),
                );
                if let Some(sh) = shake.as_deref_mut() {
                    sh.add(0.1);
                }
                emit_sfx(&mut sfx, Sfx::Explosion);
                emit_vfx(&mut vfx, VfxEvent::PinkPlumes { pos: next });
                commands.entity(entity).try_despawn();
                continue;
            }
            if g.life <= 0.0 || detonate {
                let boom = Explosion {
                    pos: next,
                    radius: def.range,
                    damage: def.damage,
                    ..default()
                };
                blow_up_grenade(&mut booms, &mut grenades, boom, GRENADE_LIFT);
                match def.class {
                    "GrenadeCluster" if flame_wave_tag.is_some() => {
                        // B.A. Broracus `GrenadeFlameWave`: spawns BFS-flooding
                        // `flameWaveExplosion` cloud through open corridors!
                        crate::player::bros::broracus::spawn_flame_wave_cloud(
                            &mut commands,
                            next,
                            &grid,
                        );
                    }
                    "GrenadeCluster" => {
                        // GrenadeCluster splits into three short-fuse bomblets.
                        let child = bro_defs::SpecialDef {
                            class: "Grenade",
                            ..def
                        };
                        for ang in [0.6_f32, 1.57, 2.55] {
                            let vel = Vec2::new(ang.cos(), ang.sin()) * 180.0;
                            commands.spawn((
                                Grenade {
                                    vel,
                                    life: 0.5,
                                    spin: 10.0,
                                    def: child,
                                    stuck: false,
                                },
                                owner,
                                sprite.clone(),
                                Transform::from_xyz(next.x, next.y, Z_BULLET - 0.2),
                            ));
                        }
                    }
                    "GrenadeHologram" => {
                        let image = sprites.map(|s| s.body.clone()).unwrap_or_default();
                        commands.spawn((
                            Sprite {
                                image,
                                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                                custom_size: Some(Vec2::splat(32.0)),
                                color: Color::srgba(0.6, 0.9, 1.0, 0.65),
                                ..default()
                            },
                            Transform::from_xyz(next.x, next.y + 15.0, Z_BULLET - 0.1),
                            HologramDecoy { timer: 5.0 },
                            owner,
                        ));
                    }
                    "GrenadeAirstrike" => {
                        // Three falling rockets from above the camera.
                        let world = grid.world_size();
                        let top = (next.y + 160.0).min(world.y - 16.0);
                        let airstrike_def = bro_defs::ProjectileDef {
                            class: "Rocket",
                            sprite: def.sprite,
                            frame_w: def.frame_w,
                            frame_h: def.frame_h,
                            frames: def.frames,
                            draw_w: def.draw_w,
                            draw_h: def.draw_h,
                            damage: 25,
                            life: 2.0,
                            size: 8.0,
                            affect_scenery: true,
                            wide: false,
                            horizontal: false,
                            explode_range: 48.0,
                            gravity: 0.0,
                            bounce_x: 0.0,
                            bounce_y: 0.0,
                            friction: 0.0,
                            max_penetrations: 0,
                        };
                        let image = sprites.and_then(|s| s.special.clone()).unwrap_or_default();
                        for dx in [-40.0_f32, 0.0, 40.0] {
                            let x = (next.x + dx).clamp(8.0, world.x - 8.0);
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(0.0, -420.0),
                                    life: airstrike_def.life,
                                    anim_time: 0.0,
                                    def: airstrike_def,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: image.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, def.frame_w, def.frame_h)),
                                    custom_size: Some(Vec2::new(def.draw_w, def.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(x, top, Z_BULLET).with_rotation(
                                    Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2),
                                ),
                            ));
                        }
                    }
                    _ => {}
                }
            }
            commands.entity(entity).try_despawn();
            continue;
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if !g.stuck {
            tf.rotate_z(g.spin * dt);
        }
    }

    turns.pass(&sfx, &mut voices, PlayerSlot::P1);

    for (we, flame_wave, flash_cloud) in &mut grid_waves {
        if let Some(mut fw) = flame_wave {
            crate::player::bros::broracus::step_flame_wave_cloud(
                &mut commands,
                we,
                &mut fw,
                &grid,
                &mut sfx,
                &mut vfx,
                dt,
            );
        }
        if let Some(mut fc) = flash_cloud {
            crate::player::bros::brohard::step_flashbang_cloud(
                &mut commands,
                we,
                &mut fc,
                &grid,
                &mut blinds,
                &mut vfx,
                dt,
            );
        }
    }
}
