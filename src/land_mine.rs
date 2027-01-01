//! Mines in the ground (`Mine`) and the signs that warn of them (`MineFieldSign`).

use std::collections::HashSet;

use bevy::prelude::*;
use platformer_core::hazards::{
    MineOutcome, find_mine_candidates, is_feet_over_mine, step_mine_fuse,
};

use crate::audio::{Sfx, emit_sfx};
use crate::decor::layer;
use crate::doodads::{DoodadSprites, EnemyClock, Mook, MookCorpse, MookExtra, feet_of, frame_rect};
use crate::enemies::ground_top_at;
use crate::hanging::{cell_of, is_frozen};
use crate::parallax::TILE;
use crate::player::{
    EnemyExplosion, Explosion, GRENADE_HALF, Grenade, Player, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, UnitBlast,
};
use crate::terrain::{HEAVY, SANDBAG, TYRE, TerrainGrid, cell_bounds};

type Cell = (i32, i32);

/// `detonationTime`.
const BEEP_TIME: f32 = 0.3;
/// The depth of the prefab in front of its block, and that of a mine that beeps.
const Z_MINE: f32 = layer(2.0);
const Z_BEEPING: f32 = layer(-15.0);
/// `Explode`: `range`, the damage, and `ExplodeUnits`.
const RADIUS: f32 = 20.0;
const DAMAGE: i32 = 20;
const UNITS: UnitBlast = UnitBlast::new(40.0, 40.0, 200.0, 300.0).raised(-6.0);
/// `CheckForTraps`: how high the feet may be over the block, and how far the rays are from
/// the middle of a unit.
const STEP_HEIGHT: f32 = 10.0;
const RAYS: [f32; 3] = [-3.0, 0.0, 3.0];
/// `Grenade.Bounce`.
const HARD_LANDING: f32 = 40.0;
/// The grenades that break on the ground and do not bounce.
const FRAGILE: [&str; 4] = [
    "GrenadeHologram",
    "GrenadeMolotov",
    "GrenadeTearGas",
    "MartiniGlass",
];

#[derive(Component)]
pub struct LandMine {
    /// The block in which it lies.
    pub cell: Cell,
    /// `detonationTime`: the seconds left once it beeps.
    pub fuse: Option<f32>,
}

impl LandMine {
    pub fn new(cell: Cell) -> Self {
        Self { cell, fuse: None }
    }

    fn top(&self) -> f32 {
        cell_bounds(self.cell.0, self.cell.1).1.y
    }

    /// `TestVanDammeAnim.CheckForTraps`.
    fn is_under(&self, feet: Vec2) -> bool {
        is_feet_over_mine(feet, self.top(), self.cell.0, STEP_HEIGHT, &RAYS, cell_of)
    }

    /// `Grenade.Bounce`: whether it lands on the block in this step.
    fn is_hit_by(&self, grenade: &Grenade, at: Vec2, dt: f32) -> bool {
        let bottom = at.y + grenade.vel.y * dt - GRENADE_HALF.y - 1.0;
        grenade.vel.y < -HARD_LANDING
            && !FRAGILE.contains(&grenade.def.class)
            && cell_of(at.x) == self.cell.0
            && (bottom..at.y).contains(&self.top())
    }
}

/// `CanPlaceInBlock`, for the `groundType` of the block's prefab and for that of the block
/// that takes its place: no barrels and tanks, bridges, tyres, sandbags, tiled roofs,
/// slabs, boulders, or steel.
fn holds_mines(grid: &TerrainGrid, (x, y): Cell) -> bool {
    let is_banned = matches!(
        grid.raw(x, y),
        0 | 4
            | 5
            | 12
            | 13
            | 16
            | 17
            | TYRE
            | 20
            | 22
            | 35
            | 38
            | 40
            | 61
            | 79
            | 80
            | SANDBAG
            | HEAVY
    );
    grid.is_solid(x, y) && !is_banned && !grid.steel_on_collapse.contains(&(x as usize, y as usize))
}

/// `MineFieldSign.SetupMines`: a sign in a cell, and a mine in one of the blocks up to two
/// cells away from it. `luck` is from 0 to 1.
pub fn lay_mine(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    (col, row): Cell,
    z_sign: f32,
    mined: &mut HashSet<Cell>,
    luck: f32,
) {
    let picture = |image: &Handle<Image>, at: Vec2, z| {
        let sprite = Sprite {
            image: image.clone(),
            rect: Some(frame_rect(0, 0, TILE)),
            custom_size: Some(Vec2::splat(TILE)),
            ..default()
        };
        (sprite, Transform::from_translation(at.extend(z)))
    };
    let at = Vec2::new(col as f32, row as f32) * TILE;
    let foot = Vec2::new(at.x, ground_top_at(grid, at));
    commands.spawn(picture(
        &sprites.mine_sign,
        foot + Vec2::Y * TILE * 0.5,
        z_sign,
    ));

    let free = find_mine_candidates(
        col,
        row,
        2,
        |x| grid.is_solid(x, row - 1) && !grid.is_solid(x, row),
        |cell| holds_mines(grid, cell) && !mined.contains(&cell),
    );
    let Some(&cell) = free.get((luck * free.len() as f32) as usize) else {
        return;
    };
    mined.insert(cell);
    let at = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
    commands.spawn((LandMine::new(cell), picture(&sprites.land_mine, at, Z_MINE)));
}

/// `Block.CheckForMine`: whoever steps on the block of a mine and a grenade that falls on
/// it set the mine off. It goes off at once if the block breaks, and spares the hero then.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_land_mines(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut booms: MessageWriter<Explosion>,
    mut enemy_booms: MessageWriter<EnemyExplosion>,
    heroes: Query<
        (&Transform, Option<&PlayerIntro>, &PlayerLife),
        (With<Player>, Without<LandMine>),
    >,
    mooks: Query<(&Transform, &MookExtra, &Mook), Without<LandMine>>,
    bodies: Query<(&Transform, &MookCorpse), Without<LandMine>>,
    grenades: Query<(&Transform, &Grenade), Without<LandMine>>,
    mut mines: Query<(Entity, &mut LandMine, &mut Transform, &mut Sprite)>,
) {
    if mines.is_empty() || is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let heroes = heroes.iter().filter(|(_, intro, life)| {
        !intro.is_some_and(|intro| intro.pending) && !life.dead && life.invuln <= 0.0
    });
    let mooks = mooks.iter().filter(|(.., mook)| mook.alive);
    let feet: Vec<Vec2> = heroes
        .map(|(tf, ..)| feet_of(tf, SPRITE_OFFSET_Y))
        .chain(mooks.map(|(tf, extra, _)| feet_of(tf, extra.kind.frame_dims().2)))
        .chain(bodies.iter().map(|(tf, body)| body.feet(tf)))
        .collect();
    for (entity, mut mine, mut tf, mut sprite) in &mut mines {
        let is_buried = grid.is_solid(mine.cell.0, mine.cell.1);
        let is_touched = mine.fuse.is_none()
            && is_buried
            && (feet.iter().any(|&feet| mine.is_under(feet))
                || grenades
                    .iter()
                    .any(|(tf, grenade)| mine.is_hit_by(grenade, tf.translation.truncate(), dt)));
        match step_mine_fuse(&mut mine.fuse, is_buried, is_touched, dt, BEEP_TIME) {
            MineOutcome::Idle | MineOutcome::Ticking => {}
            MineOutcome::Armed => {
                sprite.rect = Some(frame_rect(1, 0, TILE));
                tf.translation.z = Z_BEEPING;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }
            MineOutcome::Detonate { was_buried } => {
                if !was_buried && mine.fuse.is_some() {
                    emit_sfx(&mut sfx, Sfx::TargetBeep);
                }
                commands.entity(entity).try_despawn();
                let pos = tf.translation.truncate();
                booms.write(Explosion {
                    pos,
                    radius: RADIUS,
                    damage: DAMAGE,
                    units: UNITS,
                    ..default()
                });
                if was_buried {
                    enemy_booms.write(EnemyExplosion {
                        pos: pos + Vec2::Y * UNITS.rise,
                        radius: UNITS.kill,
                        damage: DAMAGE,
                    });
                }
                emit_sfx(&mut sfx, Sfx::Explosion);
            }
        }
    }
}
