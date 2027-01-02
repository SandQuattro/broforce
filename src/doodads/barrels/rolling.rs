use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::L1TerrainSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::doodads::corpses::spawn_mook_corpse;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mooks::{Mook, MookExtra, crush};
use crate::doodads::{DoodadSprites, EnemyBullet, EnemyClock, feet_of};
use crate::footsteps::{Move, Tread, Walker, emit_tread};
use crate::gore;
use crate::parallax::TILE;
use crate::player::{Bullet, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::{HEAVY, SMALL_CAGE, TYRE, TerrainGrid, WideCrate};
use crate::vfx::{VfxEvent, emit_vfx};

use super::propane::launch_propane;

#[derive(SystemParam)]
pub struct RollingBarrelEnv<'w> {
    pub grid: ResMut<'w, TerrainGrid>,
    pub terrain_hp: Option<ResMut<'w, crate::terrain::TerrainHealth>>,
    pub dirty: Option<ResMut<'w, crate::terrain::TerrainDirty>>,
    pub push_state: ResMut<'w, crate::terrain::BarrelPushState>,
    pub terrain_art: Option<Res<'w, L1TerrainSprites>>,
    pub sprites: Option<Res<'w, DoodadSprites>>,
    pub shake: Option<ResMut<'w, crate::vfx::CameraShake>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub treads: Option<ResMut<'w, Messages<Tread>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
}

/// A loose barrel that is hit or lands.
fn blow_up_barrel(commands: &mut Commands, barrel: Entity, variant: usize, pos: Vec2) {
    let blast = crate::player::BarrelExplosion { variant };
    commands.entity(barrel).try_despawn();
    commands.spawn((blast, Transform::from_translation(pos.extend(0.0))));
}

/// Whether the block in the cell can roll to the side of `dir`.
fn can_roll(
    grid: &TerrainGrid,
    occupied: &[(usize, usize)],
    (col, row): (usize, usize),
    dir: i32,
) -> bool {
    let boulder = grid.crate_at(col, row).map(|i| grid.crates[i]);
    let is_round = match grid.cells[row][col] {
        16 | 17 => !grid.lit_barrels.contains_key(&(col, row)),
        // `BoulderBlock.Push`.
        18 | TYRE | SMALL_CAGE => boulder.is_none(),
        HEAVY => boulder.is_some_and(WideCrate::is_small),
        _ => false,
    };
    let to = col as i32 + dir;
    is_round
        && (0..grid.width as i32).contains(&to)
        && !grid.is_solid(to, row as i32)
        && !occupied.contains(&(to as usize, row))
}

/// `Map.CanRollOntoUnits`: returns `true` when a living heavy enemy
/// (`BigGuy`, `HellBigGuy`, `HellBoomer`, `SuicideBig`, `AlienBrute`) occupies
/// `(col, row)`, stopping barrels and crates from rolling onto them.
fn heavy_blocks_cell(
    mooks: &Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (
            Without<crate::terrain::RollingBarrel>,
            Without<Player>,
            Without<Bullet>,
        ),
    >,
    col: i32,
    row: i32,
) -> bool {
    if col < 0 || row < 0 {
        return false;
    }
    let bx = col as f32 * TILE;
    let by = row as f32 * TILE;
    mooks.iter().any(|(_, mook, extra, tf)| {
        let Some(ex) = extra else {
            return false;
        };
        if !mook.alive || !(ex.kind.is_heavy() || ex.kind == MookKind::AlienBrute) {
            return false;
        }
        let (_, _, offset_y) = ex.kind.frame_dims();
        let feet = feet_of(tf, offset_y);
        let size = ex.kind.unit_size();
        let dx = (feet.x - bx).abs();
        let dy = (feet.y + size.y * 0.5 + 3.0 - by).abs();
        dx - 8.0 < size.x && dy - 12.0 < size.y
    })
}

/// Pushable, rolling, ladder-falling, impact-exploding barrels, crates, and boulders
/// (`BarrelBlock.cs:145-153`, `FallingBlock.cs:270-315, 985-1200`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rolling_barrels(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    input: Option<Res<crate::input::PlayerInput>>,
    coop_inputs: Option<Res<crate::coop::CoopInputs<crate::input::PlayerInput>>>,
    mut env: RollingBarrelEnv,
    mut z_seq: Local<u32>,
    player_q: Query<
        (
            Option<&crate::coop::PlayerSlot>,
            &Player,
            &Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        (
            Without<crate::terrain::RollingBarrel>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    mut barrels: Query<
        (
            Entity,
            &mut crate::terrain::RollingBarrel,
            &mut Transform,
            Option<&mut WideCrate>,
        ),
        (Without<Player>, Without<Mook>, Without<Bullet>),
    >,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (
            Without<crate::terrain::RollingBarrel>,
            Without<Player>,
            Without<Bullet>,
        ),
    >,
    bullets: Query<
        (Entity, &Transform),
        (
            Or<(With<Bullet>, With<EnemyBullet>)>,
            Without<crate::terrain::RollingBarrel>,
            Without<Player>,
            Without<Mook>,
        ),
    >,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    // Track cells occupied by active rolling/falling barrels so two barrels
    // never roll into the same tile.
    let mut occupied: Vec<(usize, usize)> = Vec::new();
    for (_, b, tf, _) in &barrels {
        match b.phase {
            crate::terrain::BarrelPhase::Rolling => {
                occupied.push((b.start_col, b.row));
                let dc = b.start_col as i32 + b.roll_dir;
                if dc >= 0 {
                    occupied.push((dc as usize, b.row));
                }
            }
            crate::terrain::BarrelPhase::Falling | crate::terrain::BarrelPhase::Landed => {
                let cx = ((tf.translation.x + TILE * 0.5) / TILE).floor() as i32;
                let cy = ((tf.translation.y + TILE * 0.5) / TILE).floor() as i32;
                if cx >= 0 && cy >= 0 {
                    occupied.push((cx as usize, cy as usize));
                }
            }
        }
    }

    // 1. Pushing (`TestVanDammeAnim.cs:8282`, `FallingBlock.Push`):
    // Check every alive grounded/ladder player slot (P1..P4) so co-op and
    // online Clients can push and roll barrels, propane, boulders, and crates.
    let mut pushed_slots = [false; crate::coop::MAX_LOCAL_PLAYERS];
    let mut rolls = std::mem::take(&mut env.grid.shoved);
    for (slot_opt, player, ptf, intro, life) in &player_q {
        if intro.is_some_and(|i| i.pending)
            || life.is_some_and(|l| l.dead)
            || !(player.grounded || player.on_ladder)
        {
            continue;
        }
        let slot = slot_opt.copied().unwrap_or(crate::coop::PlayerSlot::P1).0;
        let Some(inp) = (if slot == 0 {
            input.as_deref()
        } else {
            coop_inputs.as_deref().map(|c| c.get(slot))
        }) else {
            continue;
        };
        if inp.move_x.abs() <= 0.1 {
            continue;
        }
        let push_dir: i32 = if inp.move_x > 0.0 { 1 } else { -1 };
        let feet = feet_of(ptf, SPRITE_OFFSET_Y);
        let probe_x = feet.x + push_dir as f32 * (crate::player::TERRAIN_HALF.x + 3.0);
        let probe_y = feet.y + 8.0;
        let tx = ((probe_x + TILE * 0.5) / TILE).floor() as i32;
        let ty = ((probe_y + TILE * 0.5) / TILE).floor() as i32;
        if tx >= 0 && ty >= 0 && (tx as usize) < env.grid.width && (ty as usize) < env.grid.height {
            let cell = (tx as usize, ty as usize);
            let (col, row) = env.grid.tank_under(tx, ty).unwrap_or(cell);
            let dest_col = col as i32 + push_dir;
            if can_roll(&env.grid, &occupied, (col, row), push_dir)
                && !heavy_blocks_cell(&mooks, dest_col, row as i32)
            {
                if (slot as usize) < pushed_slots.len() {
                    pushed_slots[slot as usize] = true;
                }
                let (push_cell, push_force) = env.push_state.slot_mut(slot);
                if *push_cell != Some((col, row)) {
                    *push_cell = Some((col, row));
                    *push_force = 0.0;
                }
                *push_force += push_dir as f32 * dt;
                if push_force.abs() >= 0.10 {
                    rolls.push(((col, row), push_dir));
                    emit_tread(
                        &mut env.treads,
                        Walker::Hero(crate::coop::PlayerSlot(slot)),
                        Move::Push,
                        feet,
                    );
                    *push_force = 0.0;
                    *push_cell = None;
                }
            }
        }
    }
    for ((col, row), push_dir) in rolls {
        if !can_roll(&env.grid, &occupied, (col, row), push_dir)
            || heavy_blocks_cell(&mooks, col as i32 + push_dir, row as i32)
        {
            continue;
        }
        let raw = env.grid.cells[row][col];
        let boulder = env.grid.crate_at(col, row).map(|i| env.grid.crates[i]);
        let crate::terrain::Rolled { variant, turns } = env.grid.roll_cell(col, row);
        if let Some(hp) = env.terrain_hp.as_deref_mut()
            && row < hp.height
            && col < hp.width
        {
            hp.hp[row][col] = 0;
        }
        if let Some(d) = env.dirty.as_deref_mut() {
            d.0 = true;
        }
        let start_pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
        let dir_f = push_dir as f32;
        let pivot = Vec2::new(start_pos.x + 8.0 * dir_f, start_pos.y - 8.0);
        *z_seq = z_seq.wrapping_add(1);
        let block = crate::terrain::spawn_rolling_barrel(
            &mut commands,
            env.terrain_art.as_deref(),
            crate::terrain::RollingBarrel {
                raw,
                variant: boulder.map_or(variant, |boulder| boulder.look),
                turns: boulder.map_or(turns, |boulder| boulder.turns),
                phase: crate::terrain::BarrelPhase::Rolling,
                z_angle: 0.0,
                z_angle_vel: -420.0 * dir_f,
                z_angle_target: -90.0 * dir_f,
                pivot,
                start_pos,
                start_col: col,
                row,
                roll_dir: push_dir,
                rolled_onto_units: false,
                vel_y: 0.0,
                fuse: None,
            },
            start_pos,
            *z_seq,
        );
        if let Some(boulder) = boulder {
            commands.entity(block).insert(boulder);
        }
    }
    for (slot_idx, &pushed) in pushed_slots.iter().enumerate() {
        if !pushed {
            let decay = 0.3 * dt;
            let (push_cell, push_force) = env.push_state.slot_mut(slot_idx as u8);
            if push_force.abs() <= decay {
                *push_force = 0.0;
                *push_cell = None;
            } else {
                *push_force -= push_force.signum() * decay;
            }
        }
    }

    // 2. Step rolling / falling barrels and check mid-air bullet hits:
    let mut consumed_bullets: Vec<Entity> = Vec::new();
    for (ent, mut b, mut tf, boulder) in &mut barrels {
        let cur_pos = tf.translation.truncate();
        if let Some(fuse) = &mut b.fuse {
            let before = *fuse;
            *fuse -= dt;
            if *fuse <= 0.0 {
                commands.entity(ent).try_despawn();
                launch_propane(&mut commands, env.sprites.as_deref(), cur_pos, b.turns);
                emit_sfx(&mut env.sfx, Sfx::Rocket);
                continue;
            }
            if (before / 0.0667).floor() != (*fuse / 0.0667).floor() {
                emit_vfx(&mut env.vfx, VfxEvent::BarrelSparks { pos: cur_pos });
            }
        }
        if let Some((be, _)) = bullets.iter().find(|(be, btf)| {
            !consumed_bullets.contains(be)
                && (btf.translation.x - cur_pos.x).abs() <= 10.0
                && (btf.translation.y - cur_pos.y).abs() <= 10.0
        }) {
            consumed_bullets.push(be);
            commands.entity(be).try_despawn();
            // `PropaneBlock` only burns when hit (`BarrelBlock.DamageInternal`).
            if let Some(fuse) = crate::terrain::propane_fuse(b.raw) {
                b.fuse.get_or_insert(fuse);
            } else if b.raw == 18 {
                emit_sfx(&mut env.sfx, Sfx::TileBreakWood);
                emit_vfx(&mut env.vfx, VfxEvent::WoodDebris { pos: cur_pos });
                env.grid.spill(b.raw, b.variant, cur_pos);
                commands.entity(ent).try_despawn();
                continue;
            } else if matches!(b.raw, SMALL_CAGE | TYRE) {
                crate::roofs::break_up(&mut env.sfx, &mut env.vfx, b.raw, cur_pos);
                env.grid.spill(b.raw, b.variant, cur_pos);
                commands.entity(ent).try_despawn();
                continue;
            } else if b.raw != HEAVY {
                blow_up_barrel(&mut commands, ent, b.variant, cur_pos);
                continue;
            }
        }

        match b.phase {
            crate::terrain::BarrelPhase::Rolling => {
                let dir = b.roll_dir as f32;
                b.z_angle += b.z_angle_vel * dt;
                if (b.z_angle_target - b.z_angle).abs() > 55.0 {
                    b.z_angle_vel -= 120.0 * dir * dt;
                } else {
                    b.z_angle_vel -= 1200.0 * dir * dt;
                    if !b.rolled_onto_units {
                        b.rolled_onto_units = true;
                        let dest_center = Vec2::new(
                            (b.start_col as i32 + b.roll_dir) as f32 * TILE,
                            b.row as f32 * TILE,
                        );
                        for (me, mut mook, mut extra, mtf) in &mut mooks {
                            if !mook.alive {
                                continue;
                            }
                            let mfeet = feet_of(mtf, SPRITE_OFFSET_Y);
                            let mcenter = mfeet + Vec2::new(0.0, 9.0);
                            if (mcenter.x - dest_center.x).abs() <= 14.0
                                && (mcenter.y - dest_center.y).abs() <= 16.0
                            {
                                let mut survived = false;
                                if let Some(ex) = extra.as_deref_mut()
                                    && ex.hp > 5
                                {
                                    ex.hp -= 5;
                                    survived = true;
                                }
                                if survived {
                                    mook.vel.x = dir * 180.0;
                                    mook.vel.y = 120.0;
                                    emit_sfx(&mut env.sfx, Sfx::GibSplat);
                                } else {
                                    mook.alive = false;
                                    if let Some(para) =
                                        extra.as_deref_mut().and_then(|e| e.parachute.take())
                                    {
                                        commands.entity(para).try_despawn();
                                    }
                                    commands.entity(me).try_despawn();
                                    commands.entity(mook.gun).try_despawn();
                                    let who = Victim::of(extra.as_deref());
                                    let hp = extra.as_deref().map_or(1, |ex| ex.hp);
                                    let vel = Vec2::new(dir * 120.0, 60.0);
                                    spawn_mook_corpse(
                                        &mut commands,
                                        env.sprites.as_deref(),
                                        mtf.translation.truncate(),
                                        vel,
                                        mook.facing,
                                        who,
                                        Some(hp - 5),
                                    );
                                    gore::bleed(&mut env.vfx, who.kind, mfeet, vel);
                                    emit_sfx(&mut env.sfx, who.kind.voice(Sfx::MookDeath));
                                    emit_sfx(&mut env.sfx, Sfx::GibSplat);
                                }
                            }
                        }
                    }
                }
                let rad = b.z_angle.to_radians();
                let rot = Quat::from_rotation_z(rad);
                let offset = (rot * (b.start_pos - b.pivot).extend(0.0)).truncate();
                tf.translation.x = b.pivot.x + offset.x;
                tf.translation.y = b.pivot.y + offset.y;
                tf.rotation = rot * crate::terrain::quarter_turns(b.turns);

                let finished = if b.roll_dir > 0 {
                    b.z_angle <= b.z_angle_target
                } else {
                    b.z_angle >= b.z_angle_target
                };
                if finished {
                    let new_col = (b.start_col as i32 + b.roll_dir) as usize;
                    let row = b.row;
                    b.turns -= b.roll_dir;
                    let boulder = boulder.map(|mut boulder| {
                        (boulder.col, boulder.turns) = (new_col, b.turns);
                        *boulder
                    });
                    // `PropaneBlock.FinishRoll` lights the tank.
                    b.fuse = b.fuse.or(crate::terrain::propane_fuse(b.raw));
                    // The far end of a lying tank holds it as well.
                    let far_col = (new_col as i32 + b.far_end()).max(0) as usize;
                    if [new_col, far_col]
                        .iter()
                        .any(|&col| crate::terrain::is_barrel_supported(&env.grid, col, row))
                    {
                        if let Some(boulder) = boulder {
                            env.grid.stand_crate(boulder);
                        } else {
                            env.grid.cells[row][new_col] = b.raw;
                            env.grid.rolled.insert(
                                (new_col, row),
                                crate::terrain::Rolled {
                                    variant: b.variant,
                                    turns: b.turns,
                                },
                            );
                        }
                        if let Some(fuse) = b.fuse {
                            env.grid.lit_barrels.insert((new_col, row), fuse);
                        }
                        if let Some(hp) = env.terrain_hp.as_deref_mut()
                            && row < hp.height
                            && new_col < hp.width
                        {
                            hp.hp[row][new_col] = env.grid.health_of(b.raw);
                        }
                        if let Some(d) = env.dirty.as_deref_mut() {
                            d.0 = true;
                        }
                        emit_sfx(&mut env.sfx, Sfx::TileBreakStone);
                        if let Some(s) = env.shake.as_deref_mut() {
                            s.add(0.1);
                        }
                        commands.entity(ent).try_despawn();
                    } else {
                        b.phase = crate::terrain::BarrelPhase::Falling;
                        b.vel_y = -100.0;
                        tf.translation.x = new_col as f32 * TILE;
                        tf.translation.y = row as f32 * TILE;
                        tf.rotation = crate::terrain::quarter_turns(b.turns);
                        if matches!(b.raw, 18 | TYRE | HEAVY | SMALL_CAGE) {
                            commands
                                .entity(ent)
                                .remove::<crate::terrain::RollingBarrel>()
                                .insert(crate::terrain::FallingBlock {
                                    vel_y: b.vel_y,
                                    raw: b.raw,
                                    variant: b.variant,
                                    home: (new_col, row),
                                });
                        }
                    }
                }
            }
            crate::terrain::BarrelPhase::Falling => {
                b.vel_y = (b.vel_y - 1000.0 * dt).max(-1200.0);
                let prev_y = tf.translation.y;
                tf.translation.y += b.vel_y * dt;
                let pos = tf.translation.truncate();

                if b.vel_y < -40.0 {
                    let y_lo = pos.y.min(prev_y) - 8.0;
                    let y_hi = pos.y.max(prev_y) + 8.0;
                    let side = b.far_end() as f32 * TILE * 0.5;
                    for (me, mut mook, mut extra, mtf) in &mut mooks {
                        if !mook.alive {
                            continue;
                        }
                        let mfeet = feet_of(mtf, SPRITE_OFFSET_Y);
                        if (pos.x + side - mfeet.x).abs() <= 13.0 + side.abs()
                            && y_hi >= mfeet.y
                            && y_lo <= mfeet.y + 20.0
                        {
                            mook.alive = false;
                            if let Some(para) =
                                extra.as_deref_mut().and_then(|e| e.parachute.take())
                            {
                                commands.entity(para).try_despawn();
                            }
                            commands.entity(me).try_despawn();
                            commands.entity(mook.gun).try_despawn();
                            let who = Victim::of(extra.as_deref());
                            crush(&mut commands, &mut env.vfx, who, mfeet);
                            emit_sfx(&mut env.sfx, Sfx::MookDeath);
                            emit_sfx(&mut env.sfx, Sfx::GibSplat);
                        }
                    }
                }

                // Check solid non-ladder cell below (ladders `raw == 6` are passed through).
                let tx = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
                let ty_start = ((prev_y - 8.0 + TILE * 0.5) / TILE).floor() as i32;
                let ty_end = ((pos.y - 8.0 + TILE * 0.5) / TILE).floor() as i32;
                let mut hit_floor = pos.y < -44.0;
                let mut land_y = pos.y;
                if !hit_floor {
                    for ty in (ty_end..=ty_start).rev() {
                        let firm = |x| env.grid.is_solid(x, ty) && env.grid.raw(x, ty) != 6;
                        if firm(tx) || firm(tx + b.far_end()) {
                            hit_floor = true;
                            land_y = (ty as f32 * TILE + TILE).max(pos.y);
                            break;
                        }
                    }
                }
                if hit_floor {
                    if let Some(fuse) = crate::terrain::propane_fuse(b.raw) {
                        tf.translation.y = land_y;
                        b.phase = crate::terrain::BarrelPhase::Landed;
                        // Off the map it launches at once.
                        let fuse = if pos.y < -44.0 { 0.0 } else { fuse };
                        b.fuse = Some(b.fuse.unwrap_or(fuse).min(fuse));
                        if let Some(s) = env.shake.as_deref_mut() {
                            s.add(0.2);
                        }
                        continue;
                    }
                    let blast_pos = Vec2::new(pos.x, land_y);
                    blow_up_barrel(&mut commands, ent, b.variant, blast_pos);
                }
            }
            crate::terrain::BarrelPhase::Landed => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::LevelData;

    #[test]
    fn heavy_enemies_stop_rolling_barrels() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut raw_terrain = vec![vec![0u8; 12]; 6];
        raw_terrain[0].fill(1);
        raw_terrain[1][4] = 16; // barrel at (4, 1)
        let level = LevelData {
            width: 12,
            height: 6,
            raw_back: vec![vec![0u8; 12]; 6],
            raw_terrain,
            ..Default::default()
        };
        let mut grid = TerrainGrid::from_level(&level);
        grid.shoved.push(((4, 1), 1)); // try to roll barrel right into (5, 1)
        let hp = crate::terrain::TerrainHealth::from_grid(&grid);
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.init_resource::<crate::terrain::BarrelPushState>();
        app.init_resource::<crate::terrain::TerrainDirty>();
        app.add_systems(Update, update_rolling_barrels);

        // Place a heavy BigGuy in (5, 1) blocking the roll.
        app.world_mut().spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                alive: true,
                stun: 0.0,
                fire_timer: 0.0,
                fire_anim: 0.0,
                gun_frame: 0,
                frame: 0,
                frame_counter: 0.0,
                gun: Entity::PLACEHOLDER,
            },
            MookExtra {
                kind: MookKind::BigGuy,
                hp: 25,
                ..Default::default()
            },
            Transform::from_xyz(5.0 * TILE, 1.0 * TILE + SPRITE_OFFSET_Y, -90.0),
        ));

        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&crate::terrain::RollingBarrel>()
                .iter(app.world())
                .count(),
            0,
            "heavy enemy in target cell must block rolling barrel (Map.CanRollOntoUnits)"
        );
        assert_eq!(app.world().resource::<TerrainGrid>().cells[1][4], 16);
    }
}
