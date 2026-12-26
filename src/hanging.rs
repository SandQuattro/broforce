//! Bodies that hang on ropes (`PredabroRope`): the victims of Brodator's knife
//! and the skinless mooks over the pits of Hell.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, EnemyClock, Mook, MookCorpse, MookExtra, MookGun, MookKind, ThrownMook, Z_ENEMY,
    spawn_mook_entity,
};
use crate::gore;
use crate::level::{BiomeTheme, LevelData};
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::{
    ActiveBroDef, ActiveSpecialBuffs, Bullet, Flee, PanicPulse, SPRITE_OFFSET_Y,
    raycast_solid_terrain,
};
use crate::spikes::Impaled;
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

const BRODATOR: usize = 26;
/// `BroBase.PerformKnifeMeleeAttack` and `TestVanDammeAnim.Knock`.
pub const KNIFE_FORCE: Vec2 = Vec2::new(200.0, 400.0);
const KNIFE_REACH: Vec2 = Vec2::new(14.0, 24.0);

/// The rope reaches this far up to a block.
const ROPE_REACH: f32 = 256.0;
const REEL_SPEED: f32 = 200.0;
/// The feet of the body below the end of the rope.
const FEET_BELOW_ROPE: f32 = 24.0;
/// `SkinnedMook.AnimateStrungUpFrames`: 0.0334 s and a delay of 0.005 s.
const STRUGGLE_FRAME_TIME: f32 = 0.0384;
const STRUNG_FIRST_COL: usize = 15;
const CRY_INTERVAL: f32 = 0.5;

/// `PredabroRope`: it hangs from a block, and stays there without its body.
#[derive(Component)]
pub struct Rope {
    block: (i32, i32),
    anchor: Vec2,
    /// `retractionDist` on its way down to `min`.
    reel: f32,
    min: f32,
    /// `bounceTimer`: runs from 2π to 0 after the rope has pulled him up.
    bounce: f32,
}

impl Rope {
    fn pull(&mut self, dt: f32) {
        if self.reel > self.min {
            self.reel = (self.reel - REEL_SPEED * dt).max(self.min);
        } else {
            self.bounce = (self.bounce - 10.0 * dt).max(0.0);
        }
    }

    fn length(&self) -> f32 {
        self.reel + self.bounce.sin() * self.bounce
    }

    fn end(&self) -> Vec2 {
        self.anchor - Vec2::new(0.0, self.length())
    }
}

/// A body on a rope (`Unit.strungUpBy`), dead or alive.
#[derive(Component)]
pub struct Strung {
    rope: Entity,
    /// The health of a living one at the start. He falls as soon as it is less.
    health: Option<i32>,
    frame: usize,
    frame_time: f32,
    loops: u32,
    cry: f32,
}

/// A number from 0 to 1 that depends on `seed` alone.
pub fn chance(seed: f32) -> f32 {
    (seed.sin() * 43_758.547).rem_euclid(1.0)
}

pub fn cell_of(v: f32) -> i32 {
    ((v + TILE * 0.5) / TILE).floor() as i32
}

pub fn is_frozen(clock: &EnemyClock) -> bool {
    clock.cutscene.as_deref().is_some_and(|c| c.active)
        || clock.fail.as_deref().is_some_and(|f| f.active)
        || clock.hitstop.as_deref().is_some_and(|h| h.active())
}

/// `Unit.SuspendFromRope` and `PredabroRope.SetUp`: ties a rope to the block
/// above `feet`. `None` without a block within reach, or with a hanging cage in
/// the way.
fn hang_rope(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    feet: Vec2,
    z: f32,
) -> Option<Entity> {
    let col = cell_of(feet.x);
    let under = |row: i32| row as f32 * TILE - TILE * 0.5;
    let row = (cell_of(feet.y)..)
        .take_while(|&row| under(row) < feet.y + ROPE_REACH)
        .find(|&row| grid.is_solid(col, row))
        .filter(|&row| grid.raw(col, row) != 0)?;
    let anchor = Vec2::new(col as f32 * TILE, under(row));
    let reel = anchor.y - feet.y - 12.0;
    let mut min = 9.0;
    if reel > 33.0 {
        min += reel * 0.3 * chance(feet.x + feet.y);
    }
    let rope = Rope {
        block: (col, row),
        anchor,
        reel,
        min,
        bounce: std::f32::consts::TAU,
    };
    Some(rope_sprite(commands, sprites, rope, z))
}

fn rope_sprite(commands: &mut Commands, sprites: &DoodadSprites, rope: Rope, z: f32) -> Entity {
    let end = rope.end();
    commands
        .spawn((
            Sprite::from_image(sprites.rope.clone()),
            bevy::sprite::Anchor::BOTTOM_CENTER,
            Transform::from_xyz(end.x, end.y, z),
            children![(
                Sprite {
                    image: sprites.rope_end.clone(),
                    flip_x: chance(end.x * 3.0) < 0.5,
                    ..default()
                },
                Transform::from_xyz(0.0, -4.0, 0.0),
            )],
            rope,
        ))
        .id()
}

impl Strung {
    fn new(rope: Entity) -> Self {
        Self {
            rope,
            health: None,
            frame: 0,
            frame_time: STRUGGLE_FRAME_TIME,
            loops: 0,
            cry: 0.2,
        }
    }

    /// The column of the sheet. Only the bodies of Hell move.
    fn struggle(&mut self, in_hell: bool, dt: f32, seed: f32) -> usize {
        self.frame_time -= dt;
        while in_hell && self.frame_time <= 0.0 {
            self.frame_time += STRUGGLE_FRAME_TIME;
            self.frame += 1;
            if self.frame >= 4 {
                self.loops += 1;
                self.frame = 1;
                if self.loops.is_multiple_of(6) {
                    self.frame = 0;
                    self.frame_time += 2.0 + 3.0 * chance(seed + self.loops as f32);
                }
            }
        }
        STRUNG_FIRST_COL + self.frame
    }
}

/// `SkinnedMook.Start`: a living skinless mook over an empty cell and another
/// one below it hangs. `pos` is the middle of his cell. False for any other.
pub fn hang_over_pit(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    pos: Vec2,
) -> bool {
    let (col, row) = (cell_of(pos.x), cell_of(pos.y));
    if (1..=2).any(|down| grid.raw(col, row - down) != 0) {
        return false;
    }
    // Just behind every enemy.
    let z = Z_ENEMY - 0.01;
    let Some(rope) = hang_rope(commands, sprites, grid, pos, z) else {
        return false;
    };
    let mook = spawn_mook_entity(commands, sprites, pos, MookKind::Skinless, false, false);
    commands.entity(mook).insert(Strung::new(rope));
    true
}

/// Enemies with a `Unit.skinnedPrefab`.
fn has_skin(kind: MookKind) -> bool {
    matches!(
        kind,
        MookKind::Regular
            | MookKind::Suicide
            | MookKind::RiotShield
            | MookKind::Scout
            | MookKind::Grenadier
            | MookKind::Bazooka
            | MookKind::Jetpack
    )
}

/// `Mook.Damage` by the knife of a `Predabro`: a dead enemy loses his skin
/// (`TestVanDammeAnim.SkinUnit`) and hangs from the block above. A body that
/// hangs already comes down in [`crate::doodads::resolve_doodad_hits`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn hang_victims(
    mut commands: Commands,
    active_bro: Option<Res<ActiveBroDef>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut knives: Query<(&mut Bullet, &Transform), (Added<Bullet>, Without<MookCorpse>)>,
    mut corpses: Query<
        (Entity, &mut MookCorpse, &mut Sprite, &Transform),
        (Without<Strung>, Without<Bullet>),
    >,
) {
    let (Some(sprites), true) = (sprites, active_bro.is_some_and(|b| b.0.id == BRODATOR)) else {
        return;
    };
    for (mut knife, tf) in &mut knives {
        if knife.def.class != "MeleeKnife" {
            continue;
        }
        let from = tf.translation.truncate();
        let struck = knife.pierce_left < knife.def.max_penetrations as i32;
        // `Map.HitClosestUnit` takes the living before the dead.
        let mut in_reach: Vec<(f32, Entity)> = corpses
            .iter_mut()
            .filter(|(_, corpse, ..)| !struck || !corpse.grounded && corpse.time == 0.0)
            .filter_map(|(entity, corpse, _, tf)| {
                let size = corpse.kind.unit_size();
                let feet = corpse.feet(tf);
                let gap = (feet + Vec2::new(0.0, size.y * 0.5 + 3.0) - from).abs();
                let eye = from + Vec2::new(0.0, 5.0);
                let way = feet - eye;
                let near = (gap - KNIFE_REACH).cmplt(size).all()
                    && (struck || gap.element_sum() < KNIFE_REACH.y)
                    && raycast_solid_terrain(&grid, eye, way, way.length() * 0.8).is_none();
                near.then(|| (gap.element_sum(), entity))
            })
            .collect();
        in_reach.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !struck {
            in_reach.truncate(1);
            if in_reach.is_empty() {
                continue;
            }
        }
        // One swing strikes once (`meleeHasHit`).
        knife.hit_cooldown = f32::INFINITY;
        if let Some(b) = buffs.as_deref_mut() {
            b.rambro_knife_hit = true;
        }
        for (_, victim) in in_reach {
            let Ok((_, mut corpse, mut sprite, tf)) = corpses.get_mut(victim) else {
                continue;
            };
            let pos = tf.translation.truncate();
            corpse.vel = KNIFE_FORCE * Vec2::new(knife.vel.x.signum(), 1.0);
            if !struck {
                emit_sfx(&mut sfx, Sfx::GibSplat);
                let (kind, feet, damage) = (corpse.kind, corpse.feet(tf), knife.def.damage);
                corpse.hp -= damage;
                gore::cut(&mut vfx, kind, feet, damage, corpse.vel);
                gore::bleed(&mut vfx, kind, feet, corpse.vel);
            }
            corpse.grounded = false;
            if !has_skin(corpse.kind) {
                continue;
            }
            corpse.kind = MookKind::Skinless;
            sprite.image = sprites.mook_skinless.clone();
            let feet = pos - Vec2::new(0.0, SPRITE_OFFSET_Y);
            // Behind him, and before the next body.
            let z = tf.translation.z - 4e-5;
            if let Some(rope) = hang_rope(&mut commands, &sprites, &grid, feet, z) {
                corpse.vel = Vec2::ZERO;
                commands
                    .entity(victim)
                    .remove::<Impaled>()
                    .insert(Strung::new(rope));
            }
        }
    }
}

/// Moves the ropes and the bodies on them (`PredabroRope.Update`,
/// `TestVanDammeAnim.RunStrungByPredabroMovement`). A body falls when anything
/// hurts it (`SkinnedMook.StopAllHangingStuff`) or when its block is gone.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_ropes(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    level: Option<Res<LevelData>>,
    camera: Query<&Transform, With<ParallaxCamera>>,
    mut panics: Option<ResMut<Messages<PanicPulse>>>,
    mut ropes: Query<
        (Entity, &mut Rope, &mut Transform, &mut Sprite),
        (Without<ParallaxCamera>, Without<Strung>),
    >,
    mut bodies: Query<
        (
            Entity,
            &mut Strung,
            &mut Transform,
            &mut Sprite,
            Option<(&mut Mook, &mut MookExtra, Has<ThrownMook>)>,
            Option<&MookCorpse>,
        ),
        Without<ParallaxCamera>,
    >,
    mut guns: Query<&mut Visibility, With<MookGun>>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (entity, mut rope, mut tf, mut sprite) in &mut ropes {
        if !grid.is_solid(rope.block.0, rope.block.1) {
            commands.entity(entity).try_despawn();
            continue;
        }
        rope.pull(dt);
        tf.translation = rope.end().extend(tf.translation.z);
        // The strip is as long as `ROPE_REACH`, and its pattern starts below.
        let length = rope.length().max(0.0);
        sprite.rect = Some(Rect::new(0.0, ROPE_REACH - length, 2.0, ROPE_REACH));
    }

    let in_hell = level.is_some_and(|l| l.biome_theme() == BiomeTheme::Hell);
    for (entity, mut strung, mut tf, mut sprite, living, corpse) in &mut bodies {
        let rope = ropes.get(strung.rope).ok().map(|(_, rope, ..)| rope);
        let rope = rope.filter(|rope| grid.is_solid(rope.block.0, rope.block.1));
        let hurt = match &living {
            Some((_, extra, is_thrown)) => {
                let health = *strung.health.get_or_insert(extra.hp);
                extra.hp < health || extra.burning > 0.0 || *is_thrown
            }
            None => corpse.is_none_or(|c| c.vel != Vec2::ZERO),
        };
        let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let Some(rope) = rope.filter(|_| !hurt) else {
            commands.entity(entity).remove::<Strung>();
            if let Some((mut mook, mut extra, is_thrown)) = living {
                if !is_thrown {
                    mook.vel = Vec2::ZERO;
                }
                extra.was_grounded = false;
                extra.fall_start_y = feet.y;
            } else {
                sprite.rect = Some(body_rect(4));
            }
            continue;
        };
        let feet = rope.end() - Vec2::new(0.0, FEET_BELOW_ROPE);
        tf.translation = (feet + Vec2::new(0.0, SPRITE_OFFSET_Y)).extend(tf.translation.z);
        sprite.rect = Some(body_rect(strung.struggle(in_hell, dt, feet.x)));
        if let Some((mut mook, ..)) = living {
            mook.grounded = false;
            if let Ok(mut gun) = guns.get_mut(mook.gun) {
                *gun = Visibility::Hidden;
            }
        }

        // `Mook.Update`: he frightens the enemies near him. The original does
        // not run the enemies that are out of view.
        let seen = camera.single().is_ok_and(|cam| {
            let gap = (feet - cam.translation.truncate()).abs();
            gap.cmplt(Vec2::new(VIEW_HALF_WIDTH, VIEW_HALF_WIDTH * 0.6))
                .all()
        });
        if !seen && !camera.is_empty() {
            continue;
        }
        strung.cry -= dt;
        if strung.cry <= 0.0 {
            strung.cry += CRY_INTERVAL;
            if let Some(panics) = panics.as_deref_mut() {
                panics.write(PanicPulse {
                    pos: feet,
                    reach: Vec2::new(48.0, 16.0),
                    flee: Flee::Away,
                    time: 4.0,
                });
            }
        }
    }
}

fn body_rect(col: usize) -> Rect {
    let left = col as f32 * 32.0;
    Rect::new(left, 0.0, left + 32.0, 32.0)
}
