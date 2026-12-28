//! Blood on the blocks and on the back wall (`Block.Bloody`, `BloodSeepage`,
//! `BackgroundBloodSpray`).

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::assets::L1TerrainSprites;
use crate::assets::terrain_sets::{BloodStrip, EdgeBlood, TerrainSets};
use crate::blood_pool::{Blood, Fluid};
use crate::decor::layer;
use crate::doodads::{EnemyClock, Mook, MookExtra, MookKind, feet_of};
use crate::gore::RED;
use crate::hanging::{cell_of, is_frozen};
use crate::parallax::TILE;
use crate::player::SPRITE_OFFSET_Y;
use crate::terrain::{TerrainGrid, TerrainPiece};
use crate::vfx::{SLIME, VfxEvent, VfxSprites, emit_vfx, next_unit};

/// `BloodySpray` is before the units.
const Z_STAIN: f32 = layer(-7.0);
/// Just before the back wall and the boards.
const Z_SPLAT: f32 = layer(16.6);
const MAX_SPLATS: usize = 3000;
/// How far `_SliceAmount` falls from one picture of a strip to the next, and
/// where it ends.
const STAGE: f32 = 0.02;
const COVERED: f32 = 0.96;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

type Cell = (i32, i32);

/// An edge of earth that the terrain draws, and the blood that fits it.
#[derive(Component)]
pub struct Edge {
    pub cell: Cell,
    pub side: Side,
    pub blood: BloodStrip,
}

/// Blood on one side of a block.
#[derive(Component)]
pub struct Stain {
    pub cell: Cell,
    pub side: Side,
    /// `bloodAmount`, and `bloodCounter`: how much of it has come through.
    pub amount: f32,
    pub shown: f32,
    pub kind: MookKind,
    /// The block that it is on.
    raw: u8,
    /// `ParticleSpawner`: the time to the next drip, and `counterInc`.
    drips: [(f32, f32); 2],
    coats: Vec<Entity>,
}

/// The picture of a stain. Its size in the strip.
#[derive(Component)]
pub struct Coat(Vec2);

/// `BackgroundBloodSpray`.
#[derive(Component)]
pub struct WallSpray {
    vel: Vec2,
    life: f32,
    next: f32,
}

#[derive(Component)]
pub struct WallSplat;

impl Side {
    pub const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];

    pub fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub fn beside(self, (col, row): Cell) -> Cell {
        match self {
            Self::Top => (col, row + 1),
            Self::Bottom => (col, row - 1),
            Self::Left => (col - 1, row),
            Self::Right => (col + 1, row),
        }
    }

    /// The way out through it.
    pub fn way(self) -> Vec2 {
        let (x, y) = self.beside((0, 0));
        Vec2::new(x as f32, y as f32)
    }

    /// The quarter turns to the left of what stands on its top.
    pub fn turns(self) -> i32 {
        match self {
            Self::Top => 0,
            Self::Left => 1,
            Self::Bottom => 2,
            Self::Right => -1,
        }
    }
}

/// `Map.IsBlockFacingOpen`.
pub fn is_open(grid: &TerrainGrid, cell: Cell, side: Side) -> bool {
    let (beside_col, beside_row) = side.beside(cell);
    grid.is_solid(cell.0, cell.1) && !grid.is_solid(beside_col, beside_row)
}

/// `DirtBlock` and the blocks made from it.
fn is_earth(raw: u8) -> bool {
    matches!(raw, 1 | 21 | 36 | 43..=48 | 52 | 57 | 78 | 83)
}

impl Stain {
    /// None: this side is closed (`Block.CanBloody`), or the block takes no blood.
    fn new(
        grid: &TerrainGrid,
        cell: Cell,
        side: Side,
        kind: MookKind,
        rng: &mut u32,
    ) -> Option<Self> {
        let (col, row) = cell;
        let raw = grid.raw(col, row);
        // Barrels, eggs and wide crates.
        let is_dry = matches!(raw, 16 | 17 | 26 | 37 | 42)
            || grid.crate_at(col as usize, row as usize).is_some();
        (is_open(grid, cell, side) && !is_dry).then(|| Self {
            cell,
            side,
            amount: 0.0,
            shown: 0.0,
            kind,
            raw,
            drips: [0; 2].map(|_| (0.2 + next_unit(rng), 0.0)),
            coats: vec![],
        })
    }

    /// `BloodSeepage.Bloody`.
    fn soak(&mut self, fully: bool) {
        if fully {
            self.amount = 1.0;
            self.shown = self.shown.max(0.7);
            return;
        }
        // The edge of earth is `topEdge` and `bloodSprayTopPiece` in one. Below,
        // `bloodyDirection` doubles it once more.
        let times = match self.side {
            _ if !is_earth(self.raw) => 1,
            Side::Bottom => 4,
            _ => 2,
        };
        for _ in 0..times {
            self.amount = (self.amount + 0.01667 * (1.0 - 0.7 * self.amount)).min(1.0);
        }
    }

    fn middle(&self) -> Vec2 {
        Vec2::new(self.cell.0 as f32, self.cell.1 as f32) * TILE
    }

    fn rect(&self, size: Vec2) -> Rect {
        let stage = (self.shown.min(COVERED) / STAGE).floor();
        let corner = Vec2::new(stage * size.x, 0.0);
        Rect::from_corners(corner, corner + size)
    }
}

/// The side of the first block that the ray hits.
pub fn cast(grid: &TerrainGrid, from: Vec2, ray: Vec2) -> Option<(Cell, Side)> {
    let mut last = (cell_of(from.x), cell_of(from.y));
    let way = ray.normalize_or_zero();
    for step in 0..=ray.length() as i32 {
        let at = from + way * step as f32;
        let cell = (cell_of(at.x), cell_of(at.y));
        if grid.is_solid(cell.0, cell.1) {
            let side = match ((cell.0 - last.0).signum(), (cell.1 - last.1).signum()) {
                (0, 0) => return None,
                (_, -1) => Side::Top,
                (_, 1) => Side::Bottom,
                (1, _) => Side::Left,
                _ => Side::Right,
            };
            return Some((cell, side));
        }
        last = cell;
    }
    None
}

/// `Block.Bloody` for everything that asked for it.
pub fn stain_blocks(
    mut commands: Commands,
    grid: Res<TerrainGrid>,
    mut events: MessageReader<VfxEvent>,
    pools: Query<&Blood, Added<Blood>>,
    mut stains: Query<&mut Stain>,
    mut rng: Local<u32>,
) {
    // `DoodadBloodPool.AttachDownwards`.
    let pools = pools.iter().filter(|pool| pool.fluid == Fluid::Blood);
    let pools = pools.map(|blood| {
        let below = Side::Bottom.beside(blood.cell());
        (below, Side::Top, MookKind::Regular, true)
    });
    let mut wet = Vec::from_iter(pools);
    for &event in events.read() {
        match event {
            VfxEvent::StainBlock {
                cell,
                side,
                kind,
                fully,
                ..
            } => wet.push((cell, side, kind, fully)),
            // `TestVanDammeAnim.SprayBlood`.
            VfxEvent::Gibs { kind, feet, .. } => {
                let from = feet + Vec2::new(0.0, 4.0);
                let way = Vec2::from_angle(next_unit(&mut rng) * TAU);
                if let Some((cell, side)) = cast(&grid, from, way * f32::from(kind.blood())) {
                    wet.extend([(cell, side, kind, false); 2]);
                }
            }
            VfxEvent::BloodBlast { kind, feet } => {
                const RAYS: usize = 24;
                let from = feet + Vec2::new(0.0, 8.0);
                let turn = next_unit(&mut rng);
                for ray in 0..RAYS {
                    let way = Vec2::from_angle((ray as f32 + turn) * TAU / RAYS as f32);
                    if let Some((cell, side)) = cast(&grid, from, way * 40.0) {
                        wet.push((cell, side, kind, true));
                    }
                }
            }
            _ => {}
        }
    }
    if wet.is_empty() {
        return;
    }
    let mut old: HashMap<_, _> = stains.iter_mut().map(|s| ((s.cell, s.side), s)).collect();
    let mut new = HashMap::<_, Stain>::new();
    for (cell, side, kind, fully) in wet {
        let key = (cell, side);
        if let Some(stain) = old.get_mut(&key) {
            stain.soak(fully);
        } else if let Some(stain) = new.get_mut(&key) {
            stain.soak(fully);
        } else if let Some(mut stain) = Stain::new(&grid, cell, side, kind, &mut rng) {
            stain.soak(fully);
            new.insert(key, stain);
        }
    }
    for stain in new.into_values() {
        let tf = Transform::from_translation(stain.middle().extend(Z_STAIN));
        commands.spawn((stain, tf));
    }
}

/// `BloodSeepage.Update`, and the `ParticleSpawner`s of `BloodySpraybottom`.
pub fn grow_stains(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    grid: Res<TerrainGrid>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut stains: Query<(Entity, &mut Stain)>,
    mut rng: Local<u32>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (entity, mut stain) in &mut stains {
        if grid.raw(stain.cell.0, stain.cell.1) != stain.raw {
            for &coat in &stain.coats {
                commands.entity(coat).try_despawn();
            }
            commands.entity(entity).try_despawn();
            continue;
        }
        if stain.shown < stain.amount {
            stain.shown += dt * 0.2;
        }
        if stain.side != Side::Bottom {
            continue;
        }
        let below = stain.middle() - Vec2::new(0.0, TILE * 0.5 + 0.7);
        let kind = stain.kind;
        for ((wait, slower), x) in stain.drips.iter_mut().zip([-4.0, 4.0]) {
            *wait -= dt;
            if *wait < 0.0 {
                *slower = (*slower + 1.2).min(4.0);
                *wait = 0.2 + next_unit(&mut rng) + *slower;
                let x = x + 3.0 * (next_unit(&mut rng) * 2.0 - 1.0);
                let pos = below + Vec2::new(x, 0.0);
                emit_vfx(&mut vfx, VfxEvent::BloodDrip { kind, pos });
            }
        }
    }
}

impl EdgeBlood {
    fn on(&self, side: Side) -> &[BloodStrip] {
        match side {
            Side::Top => &self.top_open,
            Side::Bottom => &self.bottom,
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }
}

/// The blood for a block whose edges are not pieces of their own. The edges of skulls
/// have none.
fn blood_of(sets: &TerrainSets, raw: u8) -> Option<&EdgeBlood> {
    let blood = match raw {
        1 | 21 | 36 | 43..=48 | 57 | 78 => return None,
        52 => &sets.earth_fg.blood,
        _ => &sets.spray_blood,
    };
    Some(blood)
}

/// Shows how far every stain has come. The terrain is made anew after every
/// change, and the pictures with it.
#[allow(clippy::type_complexity)]
pub fn dress_stains(
    mut commands: Commands,
    art: Option<Res<L1TerrainSprites>>,
    grid: Res<TerrainGrid>,
    rebuilt: Query<(), (Added<TerrainPiece>, Without<Coat>)>,
    edges: Query<(Entity, &Edge)>,
    mut stains: Query<&mut Stain>,
    mut coats: Query<(&Coat, &mut Sprite)>,
) {
    let Some(art) = art else {
        return;
    };
    let is_rebuilt = !rebuilt.is_empty();
    for mut stain in &mut stains {
        for &coat in &stain.coats {
            if let Ok((&Coat(size), mut sprite)) = coats.get_mut(coat) {
                sprite.rect = Some(stain.rect(size));
            }
        }
        if !is_rebuilt && !stain.is_added() {
            continue;
        }
        let picture = |strip: &BloodStrip| {
            let sprite = Sprite {
                image: strip.piece.image.clone(),
                rect: Some(stain.rect(strip.stage)),
                custom_size: Some(strip.piece.size),
                color: if stain.kind.has_green_blood() {
                    SLIME
                } else {
                    RED
                },
                ..default()
            };
            (Coat(strip.stage), sprite)
        };
        let (col, row) = stain.cell;
        let place = row as usize * grid.width + col as usize;
        let made = if let Some(blood) = blood_of(&art.sets, stain.raw) {
            let strips = blood.on(stain.side);
            let strip = &strips[place % strips.len()];
            let at = stain.middle() + strip.piece.center;
            let z = Z_STAIN + (place * 4 + stain.side as usize) as f32 * 2e-5;
            let tf = Transform::from_translation(at.extend(z));
            vec![commands.spawn((picture(strip), tf, TerrainPiece)).id()]
        } else {
            let edges = edges.iter();
            let edges = edges.filter(|(_, e)| (e.cell, e.side) == (stain.cell, stain.side));
            // Between this edge and the next one.
            let tf = Transform::from_xyz(0.0, 0.0, 5e-5);
            let coat = |(id, edge): (_, &Edge)| {
                let coat = (picture(&edge.blood), tf, ChildOf(id));
                commands.spawn(coat).id()
            };
            edges.map(coat).collect()
        };
        stain.coats = made;
    }
}

/// `SkinnedMook.Update`: he bleeds on the block that he walks over.
pub fn trail_blood(
    time: Res<Time>,
    clock: EnemyClock,
    mut wait: Local<f32>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mooks: Query<(&Mook, &MookExtra, &Transform)>,
) {
    if is_frozen(&clock) {
        return;
    }
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = 0.1;
    for (mook, extra, tf) in &mooks {
        if extra.kind == MookKind::Skinless && mook.grounded && mook.vel.x.abs() > 5.0 {
            let feet = feet_of(tf, SPRITE_OFFSET_Y);
            let stain = VfxEvent::StainBlock {
                cell: (cell_of(feet.x), cell_of(feet.y - 4.0)),
                side: Side::Top,
                kind: extra.kind,
                fully: false,
                drop: None,
            };
            emit_vfx(&mut vfx, stain);
        }
    }
}

/// `BackgroundBloodSpray`: a jet that nobody sees stains the back wall.
#[allow(clippy::too_many_arguments)]
pub fn splash_wall(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<VfxSprites>>,
    mut events: MessageReader<VfxEvent>,
    mut sprays: Query<(Entity, &mut WallSpray, &mut Transform)>,
    splats: Query<(), With<WallSplat>>,
    mut rng: Local<u32>,
) {
    const GRAVITY: f32 = 400.0;
    const SPLAT_TIME: f32 = 0.04;
    const SIZE: f32 = 12.0;

    let Some(sprites) = sprites else {
        return;
    };
    for &event in events.read() {
        if let VfxEvent::BloodGush {
            pos,
            vel,
            is_wound: true,
            ..
        } = event
        {
            let blow = vel.normalize_or_zero() * 80.0;
            let up = Vec2::from_angle(next_unit(&mut rng) * PI);
            let spray = WallSpray {
                vel: blow + Vec2::new(vel.x.signum() * up.x * 40.0, 40.0 + up.y * 60.0),
                life: 0.3 * (0.3 + 0.7 * next_unit(&mut rng)),
                next: 0.0,
            };
            commands.spawn((spray, Transform::from_translation(pos.extend(Z_SPLAT))));
        }
    }
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let mut count = splats.iter().count();
    for (entity, mut spray, mut tf) in &mut sprays {
        spray.life -= dt;
        spray.next -= dt;
        if spray.next < 0.0 {
            spray.next += SPLAT_TIME;
            let at = tf.translation;
            let (col, row) = (cell_of(at.x), cell_of(at.y));
            // The posts of a hut are not of the back wall.
            let has_wall = !matches!(grid.back_raw(col, row), 0 | crate::roofs::HUT);
            if !has_wall || grid.is_solid(col, row) {
                spray.life = 0.0;
            } else if count < MAX_SPLATS {
                let look = (next_unit(&mut rng) * 8.0).floor() * SIZE;
                let sprite = Sprite {
                    image: sprites.blood_splat.clone(),
                    rect: Some(Rect::new(look, 0.0, look + SIZE, SIZE)),
                    ..default()
                };
                let at = at.with_z(Z_SPLAT + count as f32 * 2e-5);
                commands.spawn((WallSplat, sprite, Transform::from_translation(at)));
                count += 1;
            }
        }
        tf.translation += (spray.vel * dt).extend(0.0);
        spray.vel.y -= GRAVITY * dt;
        if spray.life <= 0.0 {
            commands.entity(entity).try_despawn();
        }
    }
}
