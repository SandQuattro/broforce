use bevy::prelude::*;

use crate::alien_flesh::is_crushed;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::corpses::MookCorpse;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mooks::{Mook, MookExtra};
use crate::doodads::pure_evil::PureEvil;
use crate::doodads::{DoodadSprites, HeroPlace, Z_DOODAD, feet_of};
use crate::flame_worm::{CRUSH_DAMAGE, strike_all};
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::player::{Player, PlayerFeedback, SPRITE_OFFSET_Y, TERRAIN_HALF, UnitBlast};
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vehicles::Roofs;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::Villager;

/// `BarrelBlock.range` of a propane tank.
const PROPANE_BLAST: f32 = 44.0;

/// Jet-propelled flying propane tank (`PropaneBlock.Launch`, `flyingTime = 1.25 s`).
#[derive(Component, Debug, Clone)]
pub struct PropaneRocket {
    pub speed: f32,
    pub timer: f32,
    pub smoke_tick: f32,
}

/// Launches the tank whose base cell is at `base`, along its own axis.
pub(super) fn launch_propane(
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
                &hero.all_feet(),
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
