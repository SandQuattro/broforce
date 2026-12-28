//! The flesh of the aliens (`AlienFleshBlock`): it grows again, wobbles, and throws the
//! hero up.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f32::consts::PI;

use bevy::prelude::*;

use crate::alien_earth::splatter;
use crate::assets::L1TerrainSprites;
use crate::assets::decor_prefabs::Bits;
use crate::audio::{Sfx, emit_sfx};
use crate::decor::layer;
use crate::doodads::{DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, feet_of};
use crate::flame_worm::{CRUSH_DAMAGE, enemy_step, strike_all, strike_hero};
use crate::parallax::TILE;
use crate::player::{EnemyExplosion, Player, PlayerFeedback, SPRITE_OFFSET_Y, TERRAIN_HALF};
use crate::stains::Side;
use crate::terrain::{TerrainGrid, collides_solid_centered, quarter_turns};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

pub const ALIEN_FLESH: u8 = 36;
/// `regenSprite` and `regenTopEdge` are before the block.
const Z_GROWTH: f32 = layer(4.0);
const Z_GROWING_EDGE: f32 = layer(3.0);
/// The frames of the growth: a pixel with each.
const GROWTH_FRAMES: i32 = 16;
/// The frames in which an edge comes or goes.
const EDGE_FRAMES: i32 = 5;
const FRAME_TIME: f32 = 0.06;
/// `standingHeadHeight` of the hero.
const HEAD_HEIGHT: f32 = 18.0;
/// `startBounceScale`, and `bounceOccilationSpeedM`.
const WAVE_SCALE: f32 = 1.6;
const WAVE_SPEED: f32 = 20.0;
/// `jumpForce` of a hero whom a bouncy block throws up (`TestVanDammeAnim.Jump`).
pub const HIGH_JUMP: f32 = 1.9;

type Cell = (i32, i32);

/// The flesh of a level, apart from its blocks.
#[derive(Clone, Debug, Default)]
pub struct Flesh {
    /// Where it was at the start: only there it grows again.
    home: BTreeSet<Cell>,
    /// The destroyed cells that have called their neighbours.
    gone: BTreeSet<Cell>,
    calls: Vec<Call>,
    growths: BTreeMap<Cell, Growth>,
    fades: HashMap<(Cell, Side), Fade>,
    /// The time to the next frame of the fades.
    fade_wait: f32,
    waves: BTreeMap<Cell, Wave>,
    /// The blocks that a blow has destroyed in this frame.
    pub broken: Vec<(usize, usize)>,
    rng: u32,
}

/// `blocksToRegenerate`: the neighbour on this side will bring the cell back.
#[derive(Clone, Debug)]
struct Call {
    cell: Cell,
    side: Side,
    wait: f32,
}

/// `regenerating`: from the neighbour on this side.
#[derive(Clone, Copy, Debug)]
struct Growth {
    side: Side,
    frame: i32,
    wait: f32,
}

/// `regeningTop` and `regenTopFrame`.
#[derive(Clone, Copy, Debug, Default)]
struct Fade {
    is_in: bool,
    frame: i32,
}

/// `BounceOn`.
#[derive(Clone, Copy, Debug, Default)]
struct Wave {
    counter: f32,
    speed: f32,
    scale: f32,
    /// `bouncePassDelay`.
    wait: f32,
}

/// What happens to a cell in a frame.
#[derive(Clone, Copy)]
enum News {
    Starts,
    /// One more pixel.
    Grows(Growth),
    IsWhole,
}

impl Growth {
    /// The solid part of the cell.
    fn part(&self, cell: Cell) -> Rect {
        let middle = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
        let way = self.way();
        let depth = self.frame as f32;
        Rect::from_center_size(
            middle - way * (TILE - depth) * 0.5,
            way.abs() * depth + way.yx().abs() * TILE,
        )
    }

    /// Where it grows to: away from the neighbour.
    fn way(&self) -> Vec2 {
        -direction(self.side)
    }

    /// `Map.CrushUnitsAgainstWallsVertical` and `CrushUnitsAgainstWallsHorizontal`: a unit
    /// between the flesh and a wall.
    fn crushes(&self, grid: &TerrainGrid, cell: Cell, feet: Vec2, size: Vec2, head: f32) -> bool {
        const REACH: f32 = 7.0;
        let way = self.way();
        let middle = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
        let face = middle + way * (self.frame as f32 - TILE * 0.5);
        let wall = (1..=2).find(|n| {
            let (dx, dy) = (way.x as i32 * n, way.y as i32 * n);
            grid.is_solid(cell.0 + dx, cell.1 + dy)
        });
        let Some(room) = wall.map(|n| (n * GROWTH_FRAMES - self.frame) as f32) else {
            return false;
        };
        if way.x == 0.0 {
            let is_near = (feet.x - face.x).abs() - REACH < size.x * 0.8;
            let is_there = if way.y > 0.0 {
                (face.y - 1.0..=face.y + head + 1.0).contains(&feet.y)
            } else {
                (face.y - head * 0.66..=face.y).contains(&feet.y)
            };
            is_near && is_there && room <= head
        } else {
            let ahead = (feet.x - face.x) * way.x;
            feet.y + size.y > face.y - REACH
                && feet.y < face.y + REACH
                && ahead > 0.0
                && ahead < room
                && room <= (size.x * 2.0).min(17.0)
        }
    }
}

impl Wave {
    /// The height of the block.
    fn stretch(&self) -> f32 {
        1.0 + self.counter.sin() * self.scale * 0.2
    }

    fn step(&mut self, dt: f32) {
        self.counter -= dt * self.speed;
        self.speed -= self.speed * (dt * 2.0).min(1.0);
        self.scale -= dt * 2.0 * (0.2 + self.scale * 0.8);
        self.wait -= dt;
    }
}

fn direction(side: Side) -> Vec2 {
    let (x, y) = side.beside((0, 0));
    Vec2::new(x as f32, y as f32)
}

impl Flesh {
    /// The flesh among the blocks of a new level.
    pub fn of(cells: &[Vec<u8>]) -> Self {
        let cells = cells.iter().zip(0..).flat_map(|(row, y)| {
            let row = row.iter().zip(0..);
            row.map(move |(&raw, x)| (raw, (x, y)))
        });
        let flesh = cells.filter(|&(raw, _)| raw == ALIEN_FLESH);
        Self {
            home: flesh.map(|(_, cell)| cell).collect(),
            ..default()
        }
    }

    /// The solid part of a cell in which flesh grows.
    pub fn grown(&self, cell: Cell) -> Option<Rect> {
        let growth = self.growths.get(&cell)?;
        (growth.frame > 0).then(|| growth.part(cell))
    }

    /// `hiddenTop` of a new block: the edge is not there yet.
    pub fn is_fading_in(&self, cell: Cell, side: Side) -> bool {
        self.fades.get(&(cell, side)).is_some_and(|fade| fade.is_in)
    }

    /// `Damage` of flesh that grows: it is gone again. False if there is none.
    pub fn tear(&mut self, cell: Cell) -> bool {
        let growth = self.growths.get(&cell);
        let is_growing = growth.is_some_and(|growth| growth.frame < GROWTH_FRAMES);
        if is_growing {
            self.gone.remove(&cell);
            self.growths.remove(&cell);
        }
        is_growing
    }

    /// `AlienFleshBlock.BounceOn`.
    pub fn bounce_on(&mut self, cell: Cell) {
        let wave = Wave {
            counter: 7.5 * PI,
            speed: WAVE_SPEED,
            scale: WAVE_SCALE,
            wait: 0.2,
        };
        self.waves.insert(cell, wave);
    }

    /// `BouncePassed`.
    fn pass_bounce(&mut self, cell: Cell, scale: f32) {
        let wave = self.waves.entry(cell).or_default();
        if scale > wave.scale {
            if (wave.stretch() - 1.0).abs() < 0.05 {
                wave.counter = 7.0 * PI;
            }
            wave.scale = scale;
            wave.speed = WAVE_SPEED * scale / WAVE_SCALE;
            wave.wait = 0.2;
        }
    }

    fn run_waves(&mut self, grid: &TerrainGrid, dt: f32) {
        // `topEdge`: a block without one does not move.
        let can_move = |(x, y)| grid.raw(x, y) == ALIEN_FLESH && !grid.is_solid(x, y + 1);
        let mut passed = vec![];
        self.waves.retain(|&cell, wave| {
            let has_waited = wave.wait > 0.0;
            wave.step(dt);
            if has_waited && wave.wait <= 0.0 && wave.scale > 0.33 {
                passed.extend(
                    [(cell.0 - 1, cell.1), (cell.0 + 1, cell.1)].map(|to| (to, wave.scale)),
                );
            }
            wave.scale > 0.0
        });
        for (cell, scale) in passed {
            if can_move(cell) {
                self.pass_bounce(cell, scale - 0.15);
            }
        }
    }

    /// `DestroyBlockInternal`: the neighbours of a destroyed block will bring it back.
    fn call_neighbours(&mut self, grid: &TerrainGrid) {
        for &cell in &self.home {
            if grid.raw(cell.0, cell.1) != 0 {
                self.gone.remove(&cell);
            } else if !self.growths.contains_key(&cell) && self.gone.insert(cell) {
                for side in Side::ALL {
                    let (shortest, longest) = match side {
                        Side::Top => (0.7, 1.2),
                        Side::Bottom => (0.5, 0.9),
                        Side::Left | Side::Right => (1.0, 1.4),
                    };
                    if self.home.contains(&side.beside(cell)) {
                        let wait = shortest + (longest - shortest) * next_unit(&mut self.rng);
                        self.calls.push(Call { cell, side, wait });
                    }
                }
            }
        }
    }

    fn grow(&mut self, grid: &TerrainGrid, dt: f32) -> Vec<(Cell, News)> {
        let mut news = vec![];
        // The box of the last frame stays until everybody has left it.
        self.growths
            .retain(|_, growth| growth.frame < GROWTH_FRAMES);
        self.call_neighbours(grid);
        self.calls.retain_mut(|call| {
            let (x, y) = call.side.beside(call.cell);
            if grid.raw(x, y) != ALIEN_FLESH {
                return true;
            }
            call.wait -= dt;
            let is_empty = grid.raw(call.cell.0, call.cell.1) == 0;
            if is_empty && call.wait <= 0.0 {
                self.growths.entry(call.cell).or_insert_with(|| {
                    news.push((call.cell, News::Starts));
                    Growth {
                        side: call.side,
                        frame: 0,
                        wait: 0.033,
                    }
                });
            }
            is_empty && call.wait > 0.0
        });
        for (&cell, growth) in &mut self.growths {
            growth.wait -= dt;
            if growth.wait <= 0.0 {
                growth.wait = FRAME_TIME;
                growth.frame += 1;
                news.push(match growth.frame {
                    GROWTH_FRAMES => (cell, News::IsWhole),
                    _ => (cell, News::Grows(*growth)),
                });
            }
        }
        news
    }

    /// `FinishRegenerating`: the edges between the new block and its neighbours go, and the
    /// others come.
    fn change_edges(&mut self, grid: &TerrainGrid, cell: Cell) {
        for side in Side::ALL {
            let beside = side.beside(cell);
            match grid.raw(beside.0, beside.1) {
                0 => {
                    self.fades.entry((cell, side)).or_default().is_in = true;
                }
                ALIEN_FLESH => {
                    let whole = Fade {
                        is_in: false,
                        frame: EDGE_FRAMES,
                    };
                    let fade = self.fades.entry((beside, side.opposite()));
                    fade.or_insert(whole).is_in = false;
                }
                _ => {}
            }
        }
    }

    /// `RunRegenSides`. True when an edge has come.
    fn run_fades(&mut self, grid: &TerrainGrid, dt: f32) -> bool {
        // Other blocks have come or gone.
        self.fades.retain(|&(cell, side), fade| {
            let beside = side.beside(cell);
            let is_open = grid.raw(beside.0, beside.1) == 0;
            grid.raw(cell.0, cell.1) == ALIEN_FLESH && fade.is_in == is_open
        });
        self.fade_wait -= dt;
        if self.fade_wait > 0.0 {
            return false;
        }
        self.fade_wait = FRAME_TIME;
        let mut has_come = false;
        self.fades.retain(|_, fade| {
            fade.frame += if fade.is_in { 1 } else { -1 };
            has_come |= fade.frame > EDGE_FRAMES;
            (1..=EDGE_FRAMES).contains(&fade.frame)
        });
        has_come
    }

    /// The pictures of what grows: the edge, the box in the sheet, and the place.
    fn pictures(&self) -> Vec<(Regrowth, Rect, Transform)> {
        let at = |cell: Cell| Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
        let growths = self
            .growths
            .iter()
            .filter(|(_, growth)| growth.frame < GROWTH_FRAMES);
        let growths = growths.map(|(&cell, growth)| {
            let row = match growth.side {
                Side::Bottom => 0.0,
                Side::Top => 1.0,
                Side::Right => 2.0,
                Side::Left => 3.0,
            };
            let corner = Vec2::new(growth.frame as f32, row) * TILE;
            let picture = Rect::from_corners(corner, corner + TILE);
            let place = Transform::from_translation(at(cell).extend(Z_GROWTH));
            (Regrowth { cell, edge: None }, picture, place)
        });
        let fades = self.fades.iter().filter(|(_, fade)| fade.frame > 0);
        let fades = fades.map(|(&(cell, side), fade)| {
            let corner = Vec2::new(272.0, 5.0 * (fade.frame - 1) as f32);
            let picture = Rect::from_corners(corner, corner + Vec2::new(16.0, 5.0));
            let turns = match side {
                Side::Top => 0,
                Side::Left => 1,
                Side::Bottom => 2,
                Side::Right => -1,
            };
            let place = at(cell) + direction(side) * 7.5;
            let place = Transform::from_translation(place.extend(Z_GROWING_EDGE))
                .with_rotation(quarter_turns(turns));
            let edge = Some(side);
            (Regrowth { cell, edge }, picture, place)
        });
        growths.chain(fades).collect()
    }
}

/// `IsBouncy`: the block under the feet that throws the hero up.
pub fn springboard(grid: &TerrainGrid, feet: Vec2) -> Option<Cell> {
    let row = (feet.y / TILE).round() as i32 - 1;
    let under =
        [0.0, -TERRAIN_HALF.x, TERRAIN_HALF.x].map(|dx| ((feet.x + dx) / TILE).round() as i32);
    let block = under.into_iter().find(|&col| grid.is_solid(col, row))?;
    matches!(grid.raw(block, row), ALIEN_FLESH | 26 | 42).then_some((block, row))
}

/// `AlienFleshBlock.Update`: destroyed flesh grows again from its neighbours, and crushes
/// those who have no way out.
#[allow(clippy::too_many_arguments)]
pub fn regrow_flesh(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let grid = &mut *grid;
    let mut flesh = std::mem::take(&mut grid.flesh);
    let mut is_changed = false;
    for (cell, news) in flesh.grow(grid, dt) {
        match news {
            News::Starts => emit_sfx(&mut fb.sfx, Sfx::FleshGrow),
            News::Grows(growth) => {
                let crushes = |feet, size, head| growth.crushes(grid, cell, feet, size, head);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    &mut mooks,
                    None,
                    (CRUSH_DAMAGE, Vec2::ZERO),
                    |kind, feet| crushes(feet, kind.unit_size(), kind.half().y * 2.0),
                );
                let size = MookKind::Regular.unit_size();
                if let Some(feet) = hero.feet().filter(|&feet| crushes(feet, size, HEAD_HEIGHT)) {
                    strike_hero(&mut enemy_booms, feet, CRUSH_DAMAGE);
                }
            }
            News::IsWhole => {
                is_changed = true;
                let (x, y) = (cell.0 as usize, cell.1 as usize);
                grid.cells[y][x] = ALIEN_FLESH;
                if let Some(hp) = fb.terrain_hp.as_deref_mut() {
                    hp.hp[y][x] = grid.health_of(ALIEN_FLESH);
                }
                emit_sfx(&mut fb.sfx, Sfx::FleshGrown);
                flesh.change_edges(grid, cell);
            }
        }
    }
    is_changed |= flesh.run_fades(grid, dt);
    grid.flesh = flesh;
    if is_changed && let Some(dirty) = fb.dirty.as_deref_mut() {
        dirty.0 = true;
    }
}

/// The growing box pushes the units before it.
#[allow(clippy::type_complexity)]
pub fn push_off_flesh(
    grid: Res<TerrainGrid>,
    mut units: Query<(&mut Transform, Option<&MookExtra>), Or<(With<Player>, With<Mook>)>>,
) {
    for (&cell, growth) in &grid.flesh.growths {
        let (part, way) = (growth.part(cell), growth.way());
        for (mut tf, extra) in &mut units {
            let (half, lift) = extra.map_or((TERRAIN_HALF, SPRITE_OFFSET_Y), |extra| {
                (extra.kind.half(), extra.kind.frame_dims().2)
            });
            let middle = feet_of(&tf, lift) + Vec2::new(0.0, half.y);
            let overlap = part.half_size() + half - (middle - part.center()).abs();
            if overlap.min_element() <= 0.0 {
                continue;
            }
            let moved = part.center() + way * (part.half_size() + half);
            let to = middle * way.yx().abs() + moved * way.abs();
            // Between the flesh and a wall there is nowhere to go.
            if !collides_solid_centered(&grid, to, half - 0.1) {
                tf.translation += (to - middle).extend(0.0);
            }
        }
    }
}

/// A picture of what grows: of the block, or of an edge.
#[derive(Component, Clone, Copy, PartialEq)]
pub struct Regrowth {
    pub cell: Cell,
    pub edge: Option<Side>,
}

pub fn show_growth(
    mut commands: Commands,
    grid: Res<TerrainGrid>,
    art: Option<Res<L1TerrainSprites>>,
    mut shown: Query<(Entity, &Regrowth, &mut Sprite)>,
) {
    let mut pictures = grid.flesh.pictures();
    for (entity, part, mut sprite) in &mut shown {
        match pictures.iter().position(|(other, ..)| other == part) {
            Some(i) => sprite.rect = Some(pictures.swap_remove(i).1),
            None => commands.entity(entity).despawn(),
        }
    }
    for (part, rect, place) in pictures {
        let sprite = Sprite {
            image: art
                .as_deref()
                .map(|art| art.flesh_growth.clone())
                .unwrap_or_default(),
            rect: Some(rect),
            ..default()
        };
        commands.spawn((part, sprite, place));
    }
}

/// A piece of the flesh in this cell, which a wave stretches from the lower side of the cell.
#[derive(Component)]
pub struct Skin(pub Cell);

pub fn wobble_flesh(
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut skins: Query<(&Skin, &mut Transform)>,
) {
    if !grid.flesh.waves.is_empty() {
        let mut flesh = std::mem::take(&mut grid.flesh);
        flesh.run_waves(&grid, time.delta_secs());
        grid.flesh = flesh;
    }
    for (Skin(cell), mut tf) in &mut skins {
        let wave = grid.flesh.waves.get(cell);
        let stretch = wave.map_or(1.0, Wave::stretch);
        if tf.scale.y != stretch {
            let bottom = (cell.1 as f32 - 0.5) * TILE;
            tf.translation.y = bottom + (tf.translation.y - bottom) * stretch / tf.scale.y;
            tf.scale.y = stretch;
        }
    }
}

/// `EffectsDestroyed`.
pub fn burst(
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    pos: Vec2,
    rng: &mut u32,
) {
    splatter(vfx, MookKind::Regular, pos, rng);
    let bits = VfxEvent::Bits {
        bits: Bits::Flesh,
        pos: pos + Vec2::new(0.0, 6.0),
        spread: 5.0,
        force: 25.0,
        vel: Vec2::ZERO,
    };
    emit_vfx(vfx, bits);
    emit_sfx(sfx, Sfx::FleshBreak);
}
