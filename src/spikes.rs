//! Spikes on the ground (`Spikes` and `Impaler`): who falls on them stays there.
//! The barbed wire of the City is one kind of them.

use bevy::prelude::*;

use crate::assets::decor_prefabs::{BLOODY_WIRE, Bits, CITY_FENCES, DecorPiece};
use crate::audio::{Sfx, emit_sfx};
use crate::bone_trap::Bone;
use crate::decor::drop_piece;
use crate::doodads::{DoodadSprites, Mook, MookCorpse, MookExtra, Z_DOODAD, batter_mook, feet_of};
use crate::hanging::Strung;
use crate::parallax::TILE;
use crate::player::{
    EnemyExplosion, Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, Z_PLAYER,
};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

const Z_BEHIND: f32 = Z_DOODAD + 0.29;
/// Before the units and behind the bullets.
const Z_BEFORE: f32 = Z_PLAYER + 4.0;
/// `TestVanDammeAnim.CheckForTraps`: nobody is hurt at a lower speed.
const DEADLY_FALL: f32 = 150.0;
/// The rays start in the middle of a unit and 3 px to the sides.
const REACH_X: f32 = TILE * 0.5 + 3.0;

pub struct Blades {
    size: Vec2,
    /// Heights of the feet above the block (`spikeTrapHarmlessHeight` and
    /// `spikeTrapHeight`) between which a hero is caught.
    from: f32,
    to: f32,
    /// `impaleOffsetY`.
    offset: f32,
    /// `SetLowerLeftBasedOnCollumn.collumnsTiling`.
    looks: i32,
    /// `impaleHeroes` is false.
    spares_hero: bool,
    /// Behind the units and before them.
    sheets: fn(&DoodadSprites) -> [Handle<Image>; 2],
}

/// `Spikes` of every theme.
pub const SHORT: Blades = Blades {
    size: Vec2::new(16.0, 16.0),
    from: 1.0,
    to: 6.0,
    offset: 0.0,
    looks: 1,
    spares_hero: false,
    sheets: |sprites| [&sprites.spikes, &sprites.spikes_front].map(Clone::clone),
};
/// `Spikes Hell`: swords.
pub const SWORDS: Blades = Blades {
    size: Vec2::new(16.0, 32.0),
    from: 10.0,
    to: 15.0,
    offset: 9.0,
    looks: 3,
    spares_hero: false,
    sheets: |sprites| [&sprites.hell_spikes, &sprites.hell_spikes_front].map(Clone::clone),
};
/// `Doodad BarbedWire Fence Foreground`: it slows the units (`slowRunningMovement`).
pub const WIRE: Blades = Blades {
    looks: 4,
    spares_hero: true,
    sheets: |sprites| {
        let fence = &CITY_FENCES[1];
        [fence.layers[0].sheet, fence.sheet].map(|sheet| sprites.decor(sheet))
    },
    ..SHORT
};
/// The wire when its block is gone (`DoodadDestroyable`).
const LOOSE_WIRE: DecorPiece = DecorPiece {
    sheet: CITY_FENCES[1].sheet,
    cell: CITY_FENCES[1].cell,
    from: [0.0, 0.0],
    turns: 0,
    mirrored: false,
    size: TILE,
    delay: 0.3,
    stuns: false,
    bits: Bits::Wire,
};

/// The blades behind the units.
#[derive(Component)]
pub struct Spikes {
    blades: &'static Blades,
    /// What they stand on.
    block: (i32, i32),
    /// The blades before the units.
    front: Entity,
}

/// A body or a dead hero on the spikes (`impaledByTransform`).
#[derive(Component)]
pub struct Impaled(pub Entity);

impl Spikes {
    /// Where the feet of a unit stay if it falls on the spikes now.
    fn catch(&self, feet: Vec2, vel: Vec2, is_hero: bool) -> Option<Vec2> {
        if is_hero && self.blades.spares_hero {
            return None;
        }
        let x = self.block.0 as f32 * TILE;
        let ground = self.block.1 as f32 * TILE + TILE * 0.5;
        let from = self.blades.from * if is_hero { 1.0 } else { 0.5 };
        let falls_in = vel.y < -DEADLY_FALL
            && (feet.x - x).abs() < REACH_X
            && (from..self.blades.to).contains(&(feet.y - ground));
        if !falls_in {
            return None;
        }
        // `Impaler.SnapUnitToPosition`.
        let feet = Vec2::new(feet.x, feet.y.clamp(ground + 2.0, ground + 3.0));
        let point = Vec2::new(x, ground + TILE * 0.5 + self.blades.offset);
        let is_near = (feet - point).abs().max_element() <= 8.0;
        Some(if is_near { feet } else { point + Vec2::Y * 3.0 })
    }
}

/// Spikes on the ground below cell `(col, row)`.
pub fn plant_spikes(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    (col, row): (i32, i32),
    blades: &'static Blades,
) {
    // `attachDownwardDistance` is 48 px.
    let Some(ground) = (row - 3..row).rev().find(|&row| grid.is_solid(col, row)) else {
        return;
    };
    let x = col as f32 * TILE;
    let y = ground as f32 * TILE + (TILE + blades.size.y) * 0.5;
    let corner = Vec2::new((col % blades.looks) as f32 * blades.size.x, 0.0);
    let [sheet, front] = (blades.sheets)(sprites);
    let [behind, before] = [(sheet, Z_BEHIND), (front, Z_BEFORE)].map(|(image, z)| {
        let sprite = Sprite {
            image,
            rect: Some(Rect::from_corners(corner, corner + blades.size)),
            custom_size: Some(blades.size),
            ..default()
        };
        (sprite, Transform::from_xyz(x, y, z + x * 1e-5))
    });
    let front = commands.spawn(before).id();
    let block = (col, ground);
    commands.spawn((
        behind,
        Spikes {
            blades,
            block,
            front,
        },
    ));
}

/// `Impaler.ImpaleUnitRPC`: the blow that kills the hero.
pub fn kill_impaled(player: &mut Player, life: &mut PlayerLife) {
    player.vel = Vec2::ZERO;
    if !life.dead {
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
}

/// `TestVanDammeAnim.CheckForTraps` and `Impaler.ImpaleUnit`. A body leaves the
/// spikes when a blow moves it (`Knock`) or the block under them breaks.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn impale(
    mut commands: Commands,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    spikes: Query<(Entity, &Spikes)>,
    bones: Query<(), With<Bone>>,
    mut blades: Query<&mut Sprite, (Without<MookCorpse>, Without<Player>)>,
    mut heroes: Query<
        (
            Entity,
            &mut Player,
            &mut PlayerLife,
            &mut Transform,
            Option<&PlayerIntro>,
            Option<&Impaled>,
        ),
        (Without<Mook>, Without<MookCorpse>),
    >,
    mut mooks: Query<
        (Entity, &mut Mook, &mut MookExtra, &mut Transform),
        (Without<Strung>, Without<MookCorpse>),
    >,
    mut bodies: Query<
        (
            Entity,
            &mut MookCorpse,
            &mut Transform,
            &mut Sprite,
            Option<&Impaled>,
        ),
        Without<Strung>,
    >,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let caught = |feet: Vec2, vel: Vec2, is_hero: bool| {
        spikes.iter().find_map(|(entity, spikes)| {
            let feet = spikes.catch(feet, vel, is_hero)?;
            Some((entity, feet))
        })
    };
    let is_there = |on: Entity| spikes.contains(on) || bones.contains(on);
    let mut bloody = vec![];

    for (entity, mut corpse, mut tf, mut sprite, impaled) in &mut bodies {
        if let Some(&Impaled(on)) = impaled {
            let stays = corpse.vel == Vec2::ZERO && is_there(on);
            if !stays {
                commands.entity(entity).remove::<Impaled>();
            }
            // `Mook.AnimateDeath`: he lies on the spikes.
            sprite.rect = Some(corpse.cell(stays));
        } else if let Some((on, at)) = caught(corpse.feet(&tf), corpse.vel, false) {
            (tf.translation.x, tf.translation.y) = (at.x, at.y + corpse.kind.frame_dims().2);
            corpse.vel = Vec2::ZERO;
            commands.entity(entity).insert(Impaled(on));
            bloody.push(on);
        }
    }

    for (victim, mut mook, mut ex, mut tf) in &mut mooks {
        let height = ex.kind.frame_dims().2;
        let feet = feet_of(&tf, height);
        let Some((on, at)) = caught(feet, mook.vel, false).filter(|_| mook.alive) else {
            continue;
        };
        (tf.translation.x, tf.translation.y) = (at.x, at.y + height);
        let damage = ex.hp + 1;
        let body = batter_mook(
            &mut commands,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            (victim, &mut mook, &mut ex, &tf),
            damage,
            Vec2::ZERO,
        );
        if let Some(body) = body {
            commands.entity(body).insert(Impaled(on));
        }
        bloody.push(on);
    }

    let is_safe = fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.is_invulnerable() || b.tank_bro.piloting.is_some());
    for (hero, mut player, mut life, mut tf, intro, impaled) in &mut heroes {
        if let Some(&Impaled(on)) = impaled {
            if !life.dead || !is_there(on) {
                commands.entity(hero).remove::<Impaled>();
            }
            continue;
        }
        if is_safe || intro.is_some_and(|i| i.pending) || life.invuln > 0.0 {
            continue;
        }
        let Some((on, at)) = caught(feet_of(&tf, SPRITE_OFFSET_Y), player.vel, true) else {
            continue;
        };
        (tf.translation.x, tf.translation.y) = (at.x, at.y + SPRITE_OFFSET_Y);
        kill_impaled(&mut player, &mut life);
        commands.entity(hero).insert(Impaled(on));
        bloody.push(on);
    }

    for (entity, spikes) in &spikes {
        if bloody.contains(&entity) {
            emit_sfx(&mut fb.sfx, Sfx::Impale);
            for sheet in [entity, spikes.front] {
                if let Ok(mut sprite) = blades.get_mut(sheet)
                    && let Some(rect) = &mut sprite.rect
                {
                    let height = rect.height();
                    (rect.min.y, rect.max.y) = (height, height * 2.0);
                }
            }
        }
        let (col, row) = spikes.block;
        let is_wire = spikes.blades.spares_hero;
        if is_wire
            && grid.wire.get(&spikes.block) == Some(&true)
            && let Some(sprites) = sprites.as_deref()
            && let Ok(mut sprite) = blades.get_mut(spikes.front)
        {
            // `Spikes.ForceBloody`.
            sprite.image = sprites.decor(BLOODY_WIRE);
        }
        if !grid.is_solid(col, row) {
            commands.entity(entity).try_despawn();
            commands.entity(spikes.front).try_despawn();
            let pos = Vec2::new(col as f32, row as f32 + 1.0) * TILE;
            if is_wire {
                grid.wire.remove(&spikes.block);
                let look = blades.get(spikes.front).cloned().unwrap_or_default();
                drop_piece(&mut commands, &LOOSE_WIRE, look, pos.extend(Z_BEFORE));
            } else {
                emit_vfx(&mut fb.vfx, VfxEvent::WoodDebris { pos });
            }
        }
    }
}
