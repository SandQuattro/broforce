//! Barrels and propane tanks that burn, fly, and roll.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::corpses::{MookCorpse, spawn_mook_corpse};
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra, crush};
use super::pure_evil::PureEvil;
use super::{
    DoodadSprites, EnemyBullet, EnemyClock, HeroPlace, WildBullet, Z_DOODAD, Z_ENEMY, feet_of,
};
use crate::alien_flesh::is_crushed;
use crate::assets::L1TerrainSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::cutscene::CutsceneState;
use crate::eggs;
use crate::flame_worm::{CRUSH_DAMAGE, strike_all};
use crate::footsteps::{Move, Tread, Walker, emit_tread};
use crate::gore;
use crate::hanging::cell_of;
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::TILE;
use crate::player::{
    Bullet, Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, TERRAIN_HALF,
    UnitBlast,
};
use crate::terrain::{HEAVY, PIPE, SMALL_CAGE, TYRE, TerrainGrid, WideCrate, move_and_collide};
use crate::vehicles::Roofs;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::Villager;

/// Jet-propelled flying propane tank (`PropaneBlock.Launch`, `flyingTime = 1.25 s`).
#[derive(Component, Debug, Clone)]
pub struct PropaneRocket {
    pub speed: f32,
    pub timer: f32,
    pub smoke_tick: f32,
}

/// Launches the tank whose base cell is at `base`, along its own axis.
fn launch_propane(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    base: Vec2,
    turns: i32,
) {
    commands.spawn((
        PropaneRocket {
            speed: 40.0,
            timer: 1.25,
            smoke_tick: 0.0,
        },
        Sprite {
            image: sprites
                .map(|sp| sp.propane_barrel.clone())
                .unwrap_or_default(),
            custom_size: Some(Vec2::new(TILE, TILE * 2.0)),
            ..default()
        },
        bevy::sprite::Anchor(Vec2::new(0.0, -0.25)),
        Transform::from_xyz(base.x, base.y, Z_DOODAD + 2.0)
            .with_rotation(crate::terrain::quarter_turns(turns)),
        Roofs::default(),
    ));
}

fn bounds_of_tank(base: Vec2, dir: Vec2) -> Rect {
    let half = dir.abs() * TILE + dir.yx().abs() * TILE * 0.5;
    Rect::from_center_half_size(base + dir * TILE * 0.5, half)
}

/// The solid top of a tank that flies along `dir`.
fn top_of_tank(base: Vec2, dir: Vec2) -> Roofs {
    let bounds = bounds_of_tank(base, dir);
    let mut roofs = Roofs::over(Vec2::ZERO, &[[bounds.min.x, bounds.max.x, bounds.max.y]]);
    roofs.0[0].is_floor = true;
    roofs
}

/// How far the wall before `face` is, if it is near.
fn room_before(grid: &TerrainGrid, face: Vec2, way: Vec2) -> Option<f32> {
    (0..3).find_map(|n| {
        let probe = face + way * TILE * n as f32;
        let (col, row) = (cell_of(probe.x), cell_of(probe.y));
        let room = (Vec2::new(col as f32, row as f32) * TILE - face).dot(way) - TILE * 0.5;
        (room >= 0.0 && grid.is_solid(col, row)).then_some(room)
    })
}

/// Burns down the fuses lit by `damage_terrain_cell` (`BarrelBlock.RunExploding`):
/// the block stays in place throwing sparks, then propane launches and
/// everything else explodes.
#[allow(clippy::too_many_arguments)]
pub fn update_lit_barrels(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    sprites: Option<Res<DoodadSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    mut dirty: ResMut<crate::terrain::TerrainDirty>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut spark_tick: Local<f32>,
) {
    if grid.lit_barrels.is_empty()
        || cutscene.is_some_and(|c| c.active)
        || fail.is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    *spark_tick -= dt;
    let emit_spark = *spark_tick <= 0.0;
    if emit_spark {
        *spark_tick = 0.0667;
    }
    let mut burnt = Vec::new();
    let grid = &mut *grid;
    for (&cell, fuse) in &mut grid.lit_barrels {
        *fuse -= dt;
        if *fuse <= 0.0 {
            burnt.push(cell);
        } else if emit_spark
            && !matches!(
                grid.cells[cell.1][cell.0],
                eggs::ACID_EGG | PIPE | MOUTH_PIPE
            )
        {
            emit_vfx(
                &mut vfx,
                VfxEvent::BarrelSparks {
                    pos: Vec2::new(cell.0 as f32, cell.1 as f32) * TILE,
                },
            );
        }
    }
    for (x, y) in burnt {
        grid.lit_barrels.remove(&(x, y));
        let raw = grid.cells[y][x];
        let crate::terrain::Rolled { variant, turns } = match raw {
            16 | 17 | 37 | eggs::ACID_EGG => {
                grid.destroyed += 1;
                grid.burn_out(x, y, 0.0)
            }
            PIPE | MOUTH_PIPE => {
                grid.collapse_cell(x, y);
                default()
            }
            // An explosion or a collapse already set it off.
            _ => continue,
        };
        if let Some(hp) = terrain_hp.as_deref_mut() {
            hp.hp[y][x] = 0;
        }
        dirty.0 = true;
        if raw == MOUTH_PIPE {
            grid.pipes.broken.push((x, y));
            continue;
        }
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        let variant = match raw {
            eggs::ACID_EGG => eggs::BLAST,
            PIPE => crate::player::PIPE_BLAST,
            _ => variant,
        };
        if raw == 17 {
            launch_propane(&mut commands, sprites.as_deref(), pos, turns);
            emit_sfx(&mut sfx, Sfx::Rocket);
        } else {
            commands.spawn((
                crate::player::BarrelExplosion { variant },
                Transform::from_xyz(pos.x, pos.y, 0.0),
            ));
        }
    }
}

/// The bright paint over the lit barrel in the cell
/// (`BarrelBlock.warningMaterial`).
#[derive(Component)]
pub struct BarrelWarning((usize, usize));

/// Whether a barrel flashes `left` s before the blast (`BarrelBlock.RunWarning`).
fn is_flashing(variant: usize, left: f32) -> bool {
    if variant == 0 {
        // Its whole fuse is 0.12 s.
        return left <= 0.053;
    }
    [(0.458, 0.5), (0.216, 0.283), (0.083, 0.15), (0.0, 0.017)]
        .iter()
        .any(|&(end, start)| left > end && left <= start)
}

pub fn flash_lit_barrels(
    mut commands: Commands,
    art: Option<Res<L1TerrainSprites>>,
    grid: Res<TerrainGrid>,
    shown: Query<(Entity, &BarrelWarning)>,
) {
    let flashes = |cell: (usize, usize), left: f32| {
        let raw = grid.cells[cell.1][cell.0];
        let variant = match raw {
            17 => 2,
            _ => crate::terrain::barrel_variant_at(&grid, cell.0, cell.1),
        };
        (matches!(raw, 16 | 17) && is_flashing(variant, left)).then_some((raw, variant))
    };
    for (paint, BarrelWarning(cell)) in &shown {
        let left = grid.lit_barrels.get(cell);
        if left.is_none_or(|&left| flashes(*cell, left).is_none()) {
            commands.entity(paint).try_despawn();
        }
    }
    for (&cell, &left) in &grid.lit_barrels {
        let Some((raw, variant)) = flashes(cell, left) else {
            continue;
        };
        if shown.iter().any(|(_, warning)| warning.0 == cell) {
            continue;
        }
        let turns = grid.rolled.get(&cell).map_or(0, |rolled| rolled.turns);
        let z = crate::terrain::Z_TILE_OVERLAY + cell.0 as f32 * 0.01 + cell.1 as f32 * 0.0001;
        commands.spawn((
            BarrelWarning(cell),
            art.as_deref()
                .map(|art| crate::terrain::warning_sprite(art, raw, variant))
                .unwrap_or_default(),
            Transform::from_xyz(cell.0 as f32 * TILE, cell.1 as f32 * TILE, z)
                .with_rotation(crate::terrain::quarter_turns(turns)),
        ));
    }
}

/// `BarrelBlock.range` of a propane tank.
const PROPANE_BLAST: f32 = 44.0;

/// Steps jet-propelled [`PropaneRocket`] cylinders (`PropaneBlock.Update`):
/// accelerates along its axis for `1.25 s`, spewing smoke & sparks, drills
/// through the blocks ahead, and blows up at metal or at the end of that time. It
/// carries those who stand on it, and crushes those whom it presses against a wall.
/// [`push_off_tanks`] keeps the others out of it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_propane_rockets(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut rockets: Query<
        (Entity, &mut PropaneRocket, &mut Transform, &mut Roofs),
        (Without<Mook>, Without<Player>),
    >,
) {
    use crate::terrain::CellDamageResult;

    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (ent, mut rk, mut tf, mut top) in &mut rockets {
        let dir = (tf.rotation * Vec3::Y).truncate();
        // Before the next step: those who ride on it have caught up with it.
        let (face, way) = (tf.translation.truncate() + dir * 22.0, dir.round());
        if let Some(room) = room_before(&grid, face, way) {
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                hero.feet(),
                (CRUSH_DAMAGE, Vec2::ZERO),
                |kind, feet| {
                    let size = (kind.unit_size(), kind.head_height());
                    is_crushed(face, way, room, feet, size)
                },
            );
        }
        rk.timer -= dt;
        rk.speed += 300.0 * dt;
        tf.translation += (dir * rk.speed * dt).extend(0.0);
        let base = tf.translation.truncate();
        *top = top_of_tank(base, dir);
        rk.smoke_tick -= dt;
        if rk.smoke_tick <= 0.0 {
            rk.smoke_tick = 0.04;
            let tail = base - dir * 6.0;
            emit_vfx(&mut fb.vfx, VfxEvent::RocketSmoke { pos: tail });
            emit_vfx(&mut fb.vfx, VfxEvent::BarrelSparks { pos: tail });
        }

        // `MapController.DamageGround(10, range 14)` just ahead of the tip.
        let drill = base + dir * 20.0;
        let (x0, x1, y0, y1) = crate::terrain::overlapping_cells(drill - 7.0, drill + 7.0);
        let mut slowed = false;
        for (x, y) in (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))) {
            let Some(hp) = fb.terrain_hp.as_deref_mut() else {
                break;
            };
            if x < 0 || y < 0 {
                continue;
            }
            let (ux, uy) = (x as usize, y as usize);
            let hit = crate::terrain::crush_terrain_cell(&mut grid, hp, ux, uy, 10);
            slowed |= hit != CellDamageResult::None;
            let CellDamageResult::Destroyed(raw) = hit else {
                continue;
            };
            if let Some(d) = fb.dirty.as_deref_mut() {
                d.0 = true;
            }
            let wood = matches!(raw, 4 | 18);
            let pos = Vec2::new(x as f32, y as f32) * TILE;
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::TileChip {
                    pos,
                    wood,
                    count: 5,
                },
            );
            emit_sfx(
                &mut fb.sfx,
                match raw {
                    4 | 18 => Sfx::TileBreakWood,
                    2 | 8 | 21 => Sfx::TileBreakStone,
                    _ => Sfx::TileBreakDirt,
                },
            );
        }
        if slowed {
            rk.speed = (rk.speed * 0.9).max(40.0);
        }

        // Steel, barrels, pipes, buried rockets and cages (0) are "Metal".
        let metal =
            crate::terrain::sweep_hit_solid_cell(&grid, base, base + dir * 24.5, Vec2::ZERO)
                .is_some_and(|(x, y, _)| matches!(grid.cells[y][x], 0 | 13 | 16 | 17 | 28 | 35));
        if rk.timer <= 0.0 || metal {
            let pos = base + dir * 8.0;
            commands.entity(ent).try_despawn();
            if let Some(b) = fb.booms.as_deref_mut() {
                b.write(crate::player::Explosion {
                    pos,
                    radius: PROPANE_BLAST,
                    damage: crate::player::BARREL_DAMAGE,
                    is_fire: true,
                    units: UnitBlast::new(PROPANE_BLAST * 1.2, PROPANE_BLAST, 200.0, 300.0).fiery(),
                });
            }
            if let Some(eb) = enemy_booms.as_deref_mut() {
                eb.write(crate::player::EnemyExplosion {
                    pos,
                    radius: PROPANE_BLAST,
                    damage: 1,
                });
            }
        }
    }
}

/// A flying tank is solid ground, whose sides move everybody out of the way
/// (`TestVanDammeAnim.ConstrainToWalls`): one that flies aside pushes them ahead of it.
#[allow(clippy::type_complexity)]
pub fn push_off_tanks(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    tanks: Query<(&PropaneRocket, &Transform)>,
    mut units: Query<
        (&mut Transform, Option<&MookExtra>, Option<&MookCorpse>),
        (
            Or<(
                With<Player>,
                With<Mook>,
                With<MookCorpse>,
                With<PureEvil>,
                With<Villager>,
            )>,
            Without<PropaneRocket>,
        ),
    >,
) {
    let dt = time.delta_secs().min(0.0334);
    for (tank, at) in &tanks {
        let dir = (at.rotation * Vec3::Y).truncate();
        let step = dir * tank.speed * dt;
        let sides = bounds_of_tank(at.translation.truncate(), dir);
        // Those who ride on it, and those whom it pushes, are a step behind it.
        let top = sides.max.y - step.y;
        // The rays begin 2 px behind the middle.
        let depth = 2.0 + step.x.abs();
        for (mut tf, extra, corpse) in &mut units {
            let kind = extra.map(|ex| ex.kind).or(corpse.map(|corpse| corpse.kind));
            let up = kind.map_or(SPRITE_OFFSET_Y, |kind| kind.frame_dims().2);
            let feet = feet_of(&tf, up);
            let head = match corpse {
                Some(_) => 10.0,
                None => kind.unwrap_or_default().head_height(),
            };
            // `toeHeight` and `headHeight - 3`: the lowest and the highest ray.
            if feet.y + 4.0 >= top || feet.y + head - 3.0 <= sides.min.y {
                continue;
            }
            let mut half = kind.map_or(TERRAIN_HALF, MookKind::half);
            half.x = kind.and_then(MookKind::half_width).unwrap_or(half.x);
            let (left, right) = (sides.min.x - feet.x, sides.max.x - feet.x);
            let aside = if (-half.x..depth).contains(&right) {
                right + half.x
            } else if (-depth..half.x).contains(&left) {
                left - half.x
            } else {
                continue;
            };
            let (moved, ..) = move_and_collide(&grid, feet, half, Vec2::new(aside, 0.0));
            tf.translation.x = moved.x;
        }
    }
}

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
    mut env: RollingBarrelEnv,
    mut z_seq: Local<u32>,
    player_q: Query<
        (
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
    let mut pushed_this_frame = false;
    let mut rolls = std::mem::take(&mut env.grid.shoved);
    if let Some(inp) = input.as_deref()
        && inp.move_x.abs() > 0.1
        && let Ok((player, ptf, intro, life)) = player_q.single()
        && !intro.is_some_and(|i| i.pending)
        && !life.is_some_and(|l| l.dead)
        && (player.grounded || player.on_ladder)
    {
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
                pushed_this_frame = true;
                if env.push_state.cell != Some((col, row)) {
                    env.push_state.cell = Some((col, row));
                    env.push_state.force = 0.0;
                }
                env.push_state.force += push_dir as f32 * dt;
                if env.push_state.force.abs() >= 0.10 {
                    rolls.push(((col, row), push_dir));
                    emit_tread(&mut env.treads, Walker::Hero, Move::Push, feet);
                    env.push_state.force = 0.0;
                    env.push_state.cell = None;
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
    if !pushed_this_frame {
        let decay = 0.3 * dt;
        if env.push_state.force.abs() <= decay {
            env.push_state.force = 0.0;
            env.push_state.cell = None;
        } else {
            env.push_state.force -= env.push_state.force.signum() * decay;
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

/// `DoodadCrate.RunBurnLogic` and `DoodadCrate.CreateExplosion`:
/// flashes cooking `Doodad Small Crate 3 Explosives`, sprays 26 wild
/// `Bullet Mook Short Damage` rounds (`500 px/s`, `life = 0.23 s`, `damage = 3`)
/// across the upper hemisphere after `1.33 s`, and detonates both cells when destroyed.
#[allow(clippy::too_many_arguments)]
pub fn update_explosive_crates(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
) {
    let Some(dt) = crate::flame_worm::enemy_step(&fb, &time) else {
        return;
    };

    // Ignite any explosive crate whose cells are currently burning.
    let burning_doodads: Vec<usize> = grid
        .crates
        .iter()
        .filter(|w| w.is_explosive() && w.cells().any(|c| grid.fires.is_burning(c)))
        .map(|w| w.doodad)
        .collect();
    for doodad in burning_doodads {
        grid.ignite_explosive_crate(doodad);
    }

    // Step cooking explosive crates.
    let mut to_collapse: Vec<(usize, usize)> = Vec::new();
    let mut flash_dirty = false;
    let crate_lookup: Vec<(usize, usize, usize, i32)> = grid
        .crates
        .iter()
        .filter(|w| w.is_explosive())
        .map(|w| (w.doodad, w.col, w.row, w.hp()))
        .collect();

    for (doodad, col, row, hp) in crate_lookup {
        let Some(cook) = grid.cooking_crates.get_mut(&doodad) else {
            continue;
        };
        cook.flash_counter += dt;
        if cook.flash_counter > 0.066 {
            cook.flash_counter -= 0.066;
            if cook.flash_count.is_multiple_of(2) && cook.counter < 1.33 {
                emit_sfx(&mut fb.sfx, Sfx::TargetBeep);
            }
            cook.flash_count += 1;
            flash_dirty = true;
        }
        // `health <= 0 && explosiveAmmunitionCounter > 0.2f` (`hp == 1` maps to `health == 0`).
        if hp <= 1 && cook.counter > 0.2 {
            to_collapse.push((col, row));
            continue;
        }
        cook.counter += dt;
        if cook.counter > 1.33 {
            cook.counter -= 0.07;
            if let Some(&dir) = cook.directions.get(cook.shots_fired) {
                let origin = Vec2::new(
                    (col + (cook.shots_fired % 2)) as f32 * TILE,
                    row as f32 * TILE + 11.5,
                );
                let vel = dir * 500.0;
                if let Some(sprites) = sprites.as_deref() {
                    commands.spawn((
                        EnemyBullet { vel, life: 0.23 },
                        WildBullet(3),
                        Sprite {
                            image: sprites.bullet.clone(),
                            custom_size: Some(Vec2::new(8.0, 4.0)),
                            flip_x: vel.x < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(origin.x, origin.y, Z_ENEMY + 0.05),
                    ));
                }
                emit_sfx(&mut fb.sfx, Sfx::Rifle);
                emit_vfx(&mut fb.vfx, VfxEvent::BarrelSparks { pos: origin });
            }
            cook.shots_fired += 1;
            if cook.shots_fired >= crate::terrain::ExplosiveCook::TOTAL_SHOTS {
                to_collapse.push((col, row));
            }
        }
    }

    if flash_dirty && let Some(dirty) = fb.dirty.as_deref_mut() {
        dirty.0 = true;
    }

    for (col, row) in to_collapse {
        grid.collapse_cell(col, row);
        if let Some(dirty) = fb.dirty.as_deref_mut() {
            dirty.0 = true;
        }
    }

    // Detonate both cells of any explosive crate that collapsed this frame (`CreateExplosion`).
    let blasts = std::mem::take(&mut grid.explosive_crate_blasts);
    for pos in blasts {
        crate::player::bros::damage_ground_range(&mut grid, &mut fb, pos, 32.0, 16);
        crate::block_fires::light_blocks(&mut grid, pos, 32.0);
        if let Some(booms) = fb.booms.as_deref_mut() {
            booms.write(crate::player::Explosion {
                pos,
                radius: 32.0,
                damage: 12,
                ..default()
            });
        }
        if let Some(ebooms) = enemy_booms.as_deref_mut() {
            ebooms.write(crate::player::EnemyExplosion {
                pos,
                radius: 42.0,
                damage: 12,
            });
        }
        emit_sfx(&mut fb.sfx, Sfx::Explosion);
        emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 32.0 });
        emit_vfx(&mut fb.vfx, VfxEvent::BarrelSparks { pos });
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
