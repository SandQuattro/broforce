use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::assets::decor_prefabs::{Bits, DecorPiece, Scaffold};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{
    DoodadSprites, EnemyClock, Mook, MookExtra, batter_mook, blind, feet_of, unit_in_reach,
};
use crate::doors::Pane;
use crate::flame_worm::enemy_step;
use crate::hanging::is_frozen;
use crate::parallax::TILE;
use crate::player::bros::damage_single_cell;
use crate::player::{Bullet, EnemyExplosion, Player, PlayerFeedback, SPRITE_OFFSET_Y};
use crate::terrain::{OneWayPlatform, OneWayPlatforms, TerrainGrid, is_loose};
use crate::vehicles::drill_carrier::ground_below;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    BESIDE, Cell, Crumbling, Decor, FORCED, FallingPiece, Impaled, Ledge, NEXT, RUIN, SHOT_REACH,
    center, picture,
};

pub fn lay_ledges(ledges: Query<&Ledge>, platforms: Option<ResMut<OneWayPlatforms>>) {
    let Some(mut platforms) = platforms else {
        return;
    };
    for Ledge(ledge) in &ledges {
        if !platforms.0.contains(ledge) {
            platforms.0.push(*ledge);
        }
    }
}

/// `AnimatedTexture` and `SlideDownOnStep`. One can stand on the mooks.
pub fn slide_impaled(
    time: Res<Time>,
    clock: EnemyClock,
    hero: Query<(&Player, &Transform), Without<Impaled>>,
    platforms: Option<ResMut<OneWayPlatforms>>,
    mut laid: Local<Vec<OneWayPlatform>>,
    mut mooks: Query<(&mut Impaled, &mut Sprite, &mut Transform)>,
) {
    let Some(mut platforms) = platforms else {
        return;
    };
    if is_frozen(&clock) || (mooks.is_empty() && laid.is_empty()) {
        return;
    }
    platforms.0.retain(|platform| !laid.contains(platform));
    laid.clear();
    let dt = clock.step(&time);
    let heroes: Vec<Vec2> = hero
        .iter()
        .filter(|(player, _)| player.grounded)
        .map(|(_, tf)| tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y)
        .collect();
    for (mut mook, mut sprite, mut tf) in &mut mooks {
        let body = mook.body;
        let stand = mook.at + Vec2::new(0.0, body.top - mook.slid);
        let is_on_it =
            |feet: Vec2| (feet.x - stand.x).abs() < body.half && (feet.y - stand.y).abs() < 0.5;
        if !mook.is_stepped && heroes.iter().copied().any(is_on_it) {
            mook.is_stepped = true;
            mook.speed = body.slide;
        }
        let down = mook.speed * dt;
        mook.slid += down;
        mook.speed *= body.drag * (1.0 - dt);
        tf.translation.y -= down;
        mook.clock += dt;
        let frame = (mook.clock / body.frame_time) as usize % body.frames;
        let aside = Vec2::new(frame as f32 * body.cell.rect[2], 0.0);
        let (rect, _) = picture(&body.cell, false);
        sprite.rect = Some(Rect::from_corners(rect.min + aside, rect.max + aside));
        laid.push(OneWayPlatform {
            min_x: stand.x - body.half,
            max_x: stand.x + body.half,
            top: stand.y - down,
            is_floor: false,
        });
    }
    platforms.0.extend_from_slice(&laid);
}

/// What a blow does to a decoration.
enum Loss {
    Leaves,
    Everything,
}

impl Decor {
    fn shell(&self) -> Shell {
        let tough = self.def.toughness.as_ref();
        let half = tough.map_or(Vec2::ZERO, |tough| Vec2::from(tough.half));
        Shell {
            center: center(self.cell) + picture(&self.def.cell, self.is_mirrored).1,
            half: half + SHOT_REACH,
            round: 0.0,
        }
    }

    /// `Doodad.DamageOptional`.
    fn take(&mut self, damage: i32) -> Option<Loss> {
        let tough = self.def.toughness.as_ref()?;
        let Some(damaged) = tough.damaged else {
            return Some(Loss::Everything);
        };
        if damage >= tough.health + RUIN || self.health <= 1 {
            return Some(Loss::Everything);
        }
        if self.spared > 0.0 {
            return None;
        }
        self.health -= 1;
        self.spared = tough.delay * if self.health <= 1 { 2.0 } else { 1.0 };
        let is_first = self.sheet != damaged;
        self.sheet = damaged;
        is_first.then_some(Loss::Leaves)
    }

    /// The blocks that fall after a scaffold, and when.
    fn load(&self, scaffold: &Scaffold, grid: &TerrainGrid) -> Vec<(Cell, f32)> {
        let has = |cell: &Cell| grid.raw(cell.0, cell.1) != 0;
        let (col, row) = self.cell;
        let (right, top) = (col + scaffold.cols, row + scaffold.rows);
        if scaffold.holds_roof {
            // `Block.SupportedByDoodad`: it knows at once.
            return Vec::from_iter(Some(((col, top), 0.0)).filter(|(cell, _)| has(cell)));
        }
        let mut load = vec![];
        let mut beside = vec![((col - 1, top), BESIDE), ((right, top), BESIDE)];
        if scaffold.cols == 1 {
            // Only next to a block, and over nothing.
            let holds = has(&(col, top));
            beside.retain(|&((side, _), _)| holds && !has(&(side, row)));
        }
        load.extend((col..right).map(|col| ((col, top), NEXT)));
        load.extend(beside);
        if scaffold.holds_sides {
            for row in row..top {
                load.extend([((right, row), NEXT), ((col - 1, row), NEXT)]);
            }
        }
        load.retain(|(cell, _)| has(cell));
        load
    }
}

fn throw_leaves(fb: &mut PlayerFeedback, pos: Vec2, force: Vec2) {
    let leaves = VfxEvent::Bits {
        bits: Bits::Leaf,
        pos: pos + Vec2::new(0.0, 3.0),
        spread: 4.0,
        force: (force.x.abs() + force.y.abs()) * 0.2,
        vel: Vec2::new(force.x * 0.2, 25.0 + force.y * 0.15),
    };
    emit_vfx(&mut fb.vfx, leaves);
}

/// `GibHolder.ExplodeFromPoint` of a web or of a trash bag.
fn burst(fb: &mut PlayerFeedback, bits: Bits, pos: Vec2) {
    let (spread, force, rise) = match bits {
        Bits::Web => (10.0, 40.0, 0.0),
        Bits::Slime => (14.0, 5.0, 0.0),
        _ => {
            // `TrashBag.Death`.
            emit_sfx(&mut fb.sfx, Sfx::TrashBreak);
            let dirt = VfxEvent::TileChip {
                pos,
                wood: false,
                count: 12,
            };
            emit_vfx(&mut fb.vfx, dirt);
            (4.0, 35.0, 50.0)
        }
    };
    let bits = VfxEvent::Bits {
        bits,
        pos,
        spread,
        force,
        vel: Vec2::new(0.0, rise),
    };
    emit_vfx(&mut fb.vfx, bits);
}

/// `DoodadPiece.Launch`: a piece with the look `sprite` falls from `at`.
pub fn drop_piece(commands: &mut Commands, piece: &'static DecorPiece, sprite: Sprite, at: Vec3) {
    let turns = Quat::from_rotation_z(piece.turns as f32 * FRAC_PI_2);
    let falling = FallingPiece {
        piece,
        at: at.truncate(),
        speed: 0.0,
        shakes: piece.delay,
    };
    let place = Transform::from_translation(at).with_rotation(turns);
    let offset = picture(&piece.cell, false).1;
    commands
        .spawn((falling, place, Visibility::Inherited))
        .with_child((sprite, Transform::from_translation(offset.extend(0.0))));
}

/// `DoodadPiece.Death`.
fn shatter(fb: &mut PlayerFeedback, piece: &DecorPiece, at: Vec2, speed: f32) {
    let force = 80.0 + (speed / 3.0 - 50.0).clamp(0.0, 200.0);
    let bits = VfxEvent::Bits {
        bits: piece.bits,
        pos: at,
        spread: piece.size,
        force,
        vel: Vec2::new(0.0, force * 0.7),
    };
    emit_vfx(&mut fb.vfx, bits);
    let sound = match piece.bits {
        Bits::Bone => Sfx::SkullBreak,
        Bits::Pot => Sfx::PotBreak,
        Bits::Glass => Sfx::BottleBreak,
        Bits::Wire => Sfx::WireLand,
        Bits::Wood | Bits::DarkWood | Bits::Bamboo => Sfx::ScaffoldBreak,
        Bits::Cardboard | Bits::FileCabinet | Bits::RubbishBin => Sfx::MetalBreak,
        _ => return,
    };
    emit_sfx(&mut fb.sfx, sound);
}

/// `Map.DamageDoodads`, `Doodad.Death` and `Doodad.Collapse`.
#[allow(clippy::type_complexity)]
pub fn strike_decor(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut blows: Blows,
    mut decors: Query<
        (Entity, &mut Decor, &mut Sprite, &Transform, Option<&Pane>),
        Without<Bullet>,
    >,
) {
    let (targets, shells): (Vec<Entity>, Vec<Shell>) = decors
        .iter()
        .filter(|(_, decor, ..)| !decor.is_bare)
        .map(|(entity, decor, ..)| (entity, decor.shell()))
        .unzip();
    let struck = blows.through(&shells, SHOT_REACH);
    let Some(dt) = enemy_step(&blows.fb, &time) else {
        return;
    };
    let image = |sheet| sprites.as_deref().map(|sprites| sprites.decor(sheet));
    let mut shot = vec![];
    for blow in struck {
        let entity = targets[blow.index];
        let Ok((_, mut decor, mut sprite, ..)) = decors.get_mut(entity) else {
            continue;
        };
        if decor.is_bare {
            continue;
        }
        let Some(loss) = decor.take(blow.damage) else {
            continue;
        };
        let tough = decor.def.toughness.as_ref();
        let is_leafy = tough.is_some_and(|tough| tough.is_leafy);
        if is_leafy {
            throw_leaves(&mut blows.fb, shells[blow.index].center, blow.force);
        }
        if let Loss::Everything = loss {
            decor.is_bare = true;
            match tough.and_then(|tough| tough.skeleton) {
                Some(skeleton) => decor.sheet = skeleton,
                None => shot.push(entity),
            }
        }
        if is_leafy {
            let sound = match loss {
                Loss::Leaves => Sfx::BushHit,
                Loss::Everything => Sfx::BushDeath,
            };
            emit_sfx(&mut blows.fb.sfx, sound);
        }
        if let Some(image) = image(decor.sheet) {
            sprite.image = image;
        }
    }
    let mut next = vec![];
    for (entity, mut decor, mut sprite, tf, pane) in &mut decors {
        let def = decor.def;
        decor.spared = (decor.spared - dt).max(0.0);
        if def.frames > 1 {
            decor.clock += dt;
            let frame = (decor.clock / def.frame_time) as usize % def.frames;
            let size = Vec2::new(def.cell.rect[2], def.cell.rect[3]);
            let cell = Vec2::new((frame % def.in_row) as f32, (frame / def.in_row) as f32);
            let corner = Vec2::new(def.cell.rect[0], def.cell.rect[1]) + cell * size;
            sprite.rect = Some(Rect::from_corners(corner, corner + size));
        }
        if let Some(left) = &mut decor.falls {
            *left -= dt;
        }
        let is_shot = shot.contains(&entity);
        let has_lost_base = decor
            .bases
            .iter()
            .any(|&(col, row)| !grid.is_solid(col, row));
        let has_lost_roof = decor
            .roof
            .is_some_and(|top| !grid.roofs.held.contains(&top));
        let has_lost_hold = has_lost_base || has_lost_roof;
        if !is_shot && !has_lost_hold && decor.falls.is_none_or(|left| left > 0.0) {
            continue;
        }
        blows.commands.entity(entity).try_despawn();
        if let Some(pane) = pane {
            pane.burst(&mut blows.fb, Vec2::ZERO);
        }
        if let Some(bits) = def.gibs {
            burst(&mut blows.fb, bits, tf.translation.truncate());
        }
        let side = if decor.is_mirrored { -1.0 } else { 1.0 };
        for piece in def.pieces {
            let at = center(decor.cell) + Vec2::new(piece.from[0] * side, piece.from[1]);
            if is_shot {
                shatter(&mut blows.fb, piece, at, 0.0);
                continue;
            }
            let sprite = Sprite {
                image: image(piece.sheet).unwrap_or_default(),
                rect: Some(picture(&piece.cell, false).0),
                flip_x: piece.mirrored != decor.is_mirrored,
                ..default()
            };
            drop_piece(
                &mut blows.commands,
                piece,
                sprite,
                at.extend(tf.translation.z),
            );
        }
        if let Some(scaffold) = &def.scaffold {
            next.extend(decor.above);
            for (cell, left) in decor.load(scaffold, &grid) {
                blows.commands.spawn(Crumbling { cell, left });
            }
        }
    }
    for above in next {
        if let Ok((_, mut decor, ..)) = decors.get_mut(above) {
            decor.falls.get_or_insert(NEXT);
        }
    }
}

/// `Block.CollapseForced`.
pub fn crumble(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut blocks: Query<(Entity, &mut Crumbling)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut block) in &mut blocks {
        block.left -= dt;
        if block.left > 0.0 {
            continue;
        }
        commands.entity(entity).try_despawn();
        let (col, row) = block.cell;
        if let (Ok(col), Ok(row)) = (usize::try_from(col), usize::try_from(row)) {
            grid.roofs.held.remove(&(col, row));
            if is_loose(grid.raw(block.cell.0, block.cell.1)) {
                grid.disturb(block.cell.0, block.cell.1);
                continue;
            }
            let at = center(block.cell);
            damage_single_cell(&mut grid, &mut fb, col, row, at, FORCED);
        }
    }
}

/// `DoodadPiece.Update`.
#[allow(clippy::too_many_arguments)]
pub fn drop_pieces(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut pieces: Query<(Entity, &mut FallingPiece, &mut Transform)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform), Without<FallingPiece>>,
) {
    const GRAVITY: f32 = 900.0;
    const DAMAGE: i32 = 3;
    /// `Mook.Damage` of `DamageType.Stun`.
    const BLIND_TIME: f32 = 4.0;

    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut falling, mut tf) in &mut pieces {
        let piece = falling.piece;
        if falling.shakes > 0.0 {
            falling.shakes -= dt;
            let aside = (time.elapsed_secs() * 60.0).sin();
            tf.translation.x = (falling.at.x + aside).round();
            continue;
        }
        falling.speed += GRAVITY * dt;
        let half = piece.size * 0.5;
        let down = falling.speed * dt;
        let ground = ground_below(&grid, falling.at + Vec2::new(0.0, 4.0), piece.size + 7.0);
        let mut is_broken = false;
        if let Some(ground) = ground.filter(|ground| falling.at.y - down - half < *ground) {
            falling.at.y = ground + half;
            is_broken = true;
        } else {
            falling.at.y -= down;
            if piece.stuns {
                let edge = falling.at - Vec2::new(0.0, half);
                let reach = Vec2::splat(piece.size);
                let hit = mooks.iter_mut().find(|(_, mook, ex, tf)| {
                    let feet = feet_of(tf, ex.kind.frame_dims().2);
                    mook.alive && unit_in_reach(edge, reach, feet, ex.kind.unit_size())
                });
                if let Some((victim, mut mook, mut ex, tf)) = hit {
                    let force = Vec2::new(0.0, falling.speed * 0.5);
                    let sprites = sprites.as_deref();
                    let body = (victim, &mut *mook, &mut *ex, tf);
                    batter_mook(
                        &mut commands,
                        &mut fb,
                        &mut enemy_booms,
                        sprites,
                        body,
                        DAMAGE,
                        force,
                    );
                    blind(&mut mook, &mut ex, BLIND_TIME, time.elapsed_secs());
                    is_broken = true;
                }
            }
        }
        // It falls into the depth below the level.
        if is_broken {
            shatter(&mut fb, piece, falling.at, falling.speed);
        }
        if is_broken || falling.at.y < -TILE * 4.0 {
            commands.entity(entity).try_despawn();
        }
        let at = falling.at.round();
        (tf.translation.x, tf.translation.y) = (at.x, at.y);
    }
}
