//! Saw blades (`SawBlade`): they cut whoever touches them. A blade that is shot
//! off its holder rolls away and digs through the blocks in its way.

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, SoundBank, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookCorpse, MookExtra, MookKind, frame_rect, unit_in_reach,
};
use crate::flame_worm::{FRAME, enemy_step, strike_all};
use crate::hanging::{cell_of, chance};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::damage_single_cell;
use crate::player::{EnemyExplosion, Player, PlayerFeedback};
use crate::save::GameSettings;
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{Breakable, VfxEvent, emit_vfx};

/// `rotSpeed`, degrees per second (`SawBlade`: 1000, `SawBlade Hell`: 700).
const SPIN: f32 = 1000.0;
const HELL_SPIN: f32 = 700.0;
/// The `SphereCollider` on the holder and off it.
const HELD_RADIUS: f32 = 9.0;
const LOOSE_RADIUS: f32 = 15.0;
const HELD_HP: i32 = 5;
const LOOSE_HP: i32 = 3;
/// `invulnerabilityTime` after it comes loose.
const GUARD: f32 = 0.25;
const GRAVITY: f32 = 1100.0;
const ROLL_SPEED: f32 = 150.0;
/// `terrainHitsLeft`.
const WALLS: u8 = 4;
/// `maxTravelDistance`, in cells.
const RANGE: f32 = 20.0;
const DIG_DAMAGE: i32 = 15;
/// `DamageGround` takes half of the range that it is given.
const DIG_REACH: f32 = 12.0;
const STEEL_REACH: f32 = 7.5;
/// `IsItSortOfVisible`.
const SIGHT_MARGIN: f32 = 128.0;
/// `attachDownwardDistance`, in cells.
const ATTACH_DEPTH: i32 = 3;
/// The rolloff of the hum.
const HUM_NEAR: f32 = 64.0;
const HUM_FAR: f32 = 192.0;

/// Where a blade cuts: the middle, the reach, and the force of a zone, for a
/// blade that turns to the right.
const ZONES: [(Vec2, f32, Vec2); 4] = [
    (Vec2::new(-8.0, 0.0), 10.0, Vec2::new(0.0, 100.0)),
    (Vec2::new(8.0, 0.0), 10.0, Vec2::new(0.0, -50.0)),
    (Vec2::new(0.0, 8.0), 6.0, Vec2::new(50.0, 0.0)),
    (Vec2::new(0.0, -8.0), 8.0, Vec2::new(-10.0, 50.0)),
];
/// The place and the way of the blood from every zone.
const SPURTS: [(Vec2, Vec2); 4] = [
    (Vec2::new(-4.0, 0.0), Vec2::new(0.0, 350.0)),
    (Vec2::new(4.0, 0.0), Vec2::new(0.0, -350.0)),
    (Vec2::new(0.0, 4.0), Vec2::new(350.0, 0.0)),
    (Vec2::new(-4.0, 0.0), Vec2::new(-350.0, 0.0)),
];

#[derive(Component)]
pub struct SawBlade {
    /// `rotationDirection`: 1 turns and rolls to the right.
    side: f32,
    spin: f32,
    hp: i32,
    is_loose: bool,
    vel: Vec2,
    /// The cell in which it came loose.
    from: Vec2,
    guard: f32,
    /// `hitDelay` and `sparkDelay`.
    tick: f32,
    spark_delay: f32,
    /// `bloodCounter` and `bloodLevel`.
    wet: f32,
    look: usize,
    has_bounced: bool,
    walls: u8,
    last_wall: Vec2,
}

/// What the blade turns on.
#[derive(Component)]
pub struct SawHolder {
    blade: Entity,
    /// `attachedToBlock`.
    block: Option<(i32, i32)>,
}

/// The common sound of all the blades.
#[derive(Component)]
pub struct SawHum;

/// Puts a blade that turns to the `side` at a point of the level.
pub fn mount_blade(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    (col, row): (i32, i32),
    side: f32,
    z: f32,
) {
    let pos = Vec2::new(col as f32, row as f32) * TILE;
    // `attatchToTerrain` is on for the left one alone.
    let mut below = (row - ATTACH_DEPTH..row).rev().map(|row| (col, row));
    let block = below.find(|&(col, row)| side < 0.0 && grid.is_solid(col, row));
    let sheet = if grid.is_hell {
        &sprites.saw_blade_hell
    } else {
        &sprites.saw_blade
    };
    let spin = if grid.is_hell { HELL_SPIN } else { SPIN };
    spawn_blade_pair(commands, sheet, pos, side, spin, block, z);
}

/// Mounts a saw blade + holder attached to a moving boss (`Vertical Boss Machine`),
/// returning `(holder_entity, blade_entity)` so the boss can carry both until detached.
pub fn mount_attached_blade(
    commands: &mut Commands,
    sheet: &Handle<Image>,
    pos: Vec2,
    side: f32,
    z: f32,
) -> (Entity, Entity) {
    spawn_blade_pair(commands, sheet, pos, side, SPIN, None, z)
}

fn spawn_blade_pair(
    commands: &mut Commands,
    sheet: &Handle<Image>,
    pos: Vec2,
    side: f32,
    spin: f32,
    block: Option<(i32, i32)>,
    z: f32,
) -> (Entity, Entity) {
    let saw = SawBlade {
        side,
        spin: spin * side,
        hp: HELD_HP,
        is_loose: false,
        vel: Vec2::ZERO,
        from: Vec2::ZERO,
        guard: 0.0,
        tick: 0.0,
        spark_delay: 0.0,
        wet: 0.0,
        look: 0,
        has_bounced: false,
        walls: WALLS,
        last_wall: Vec2::ZERO,
    };
    let sprite = Sprite {
        image: sheet.clone(),
        rect: Some(frame_rect(0, 0, 32.0)),
        flip_x: side < 0.0,
        ..default()
    };
    let at = Transform::from_translation(pos.extend(z));
    let blade = commands.spawn((saw, sprite, at)).id();
    let sprite = Sprite {
        image: sheet.clone(),
        rect: Some(Rect::new(0.0, 32.0, 48.0, 48.0)),
        ..default()
    };
    let at = Transform::from_translation(pos.extend(z - 0.002));
    let holder = commands
        .spawn((SawHolder { blade, block }, sprite, at))
        .id();
    (holder, blade)
}

/// `BossBlockSawBlade.FireWeapon`: drops a loose spinning saw blade from a
/// ceiling-mounted `WallOfGuns` turret (`var 5, 6, 7`).
pub fn spawn_dropped_blade(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    is_hell: bool,
    pos: Vec2,
    side: f32,
    z: f32,
) {
    let sheet = if is_hell {
        &sprites.saw_blade_hell
    } else {
        &sprites.saw_blade
    };
    let saw = SawBlade {
        side,
        spin: (if is_hell { HELL_SPIN } else { SPIN }) * side,
        hp: LOOSE_HP,
        is_loose: true,
        vel: Vec2::ZERO,
        from: Vec2::new(cell_of(pos.x) as f32, cell_of(pos.y) as f32),
        guard: 0.0,
        tick: 0.0,
        spark_delay: 0.0,
        wet: 0.0,
        look: 0,
        has_bounced: false,
        walls: WALLS,
        last_wall: Vec2::ZERO,
    };
    let sprite = Sprite {
        image: sheet.clone(),
        rect: Some(frame_rect(0, 0, 32.0)),
        flip_x: side < 0.0,
        ..default()
    };
    commands.spawn((saw, sprite, Transform::from_translation(pos.extend(z))));
}

impl SawBlade {
    pub fn is_loose(&self) -> bool {
        self.is_loose
    }

    fn radius(&self) -> f32 {
        if self.is_loose {
            LOOSE_RADIUS
        } else {
            HELD_RADIUS
        }
    }

    /// `Damage`. True when the blade breaks.
    fn take(&mut self, sfx: &mut Option<ResMut<Messages<Sfx>>>, at: Vec2, damage: i32) -> bool {
        if self.is_loose && self.guard > 0.0 {
            return false;
        }
        self.hp -= damage;
        if self.hp >= 0 || self.is_loose {
            return self.hp < 0;
        }
        self.is_loose = true;
        self.hp = LOOSE_HP;
        self.guard = GUARD;
        self.from = Vec2::new(cell_of(at.x) as f32, cell_of(at.y) as f32);
        emit_sfx(sfx, Sfx::SawDetach);
        false
    }

    /// `RunMovement`.
    fn roll(&mut self, grid: &TerrainGrid, fb: &mut PlayerFeedback, at: Vec2, dt: f32) -> Vec2 {
        self.guard -= dt;
        self.vel.y -= GRAVITY * dt;
        // The highest top of a block below the middle.
        let row = ((at.y - TILE * 0.5) / TILE).floor() as i32;
        let stands = [-8.0, 0.0, 8.0].map(|dx| grid.is_solid(cell_of(at.x + dx), row));
        if self.vel.y < 0.0 && stands.contains(&true) {
            self.vel.y *= -0.75;
            self.has_bounced = true;
            if self.vel.y > 20.0 {
                emit_sfx(&mut fb.sfx, Sfx::SawBounce);
            }
            if self.spark_delay <= 0.0 {
                self.spark_delay = FRAME;
                let vel = Vec2::new(self.vel.x * -0.5, 0.0);
                spark(fb, at - Vec2::new(0.0, 12.0), vel);
            }
            if self.vel.x.abs() < ROLL_SPEED {
                self.vel.x = (self.vel.x + self.spin * 0.1).clamp(-ROLL_SPEED, ROLL_SPEED);
                self.spin *= 0.9;
            }
        }
        at + self.vel * dt
    }

    /// `Death`.
    fn shatter(&self, commands: &mut Commands, fb: &mut PlayerFeedback, entity: Entity, at: Vec2) {
        commands.entity(entity).try_despawn();
        emit_sfx(&mut fb.sfx, Sfx::SawBreak);
        drop_gibs(fb, at, self.vel);
    }

    /// `PossiblyIncreaseBladeBloodiness`.
    fn redden(&mut self) {
        self.wet += 1.0;
        let is_wet = match self.look {
            0 => true,
            1 => self.wet > 5.0,
            2 => self.wet > 10.0,
            _ => false,
        };
        self.look += usize::from(is_wet);
    }
}

/// `EffectsController.CreateSparkShower`.
fn spark(fb: &mut PlayerFeedback, pos: Vec2, vel: Vec2) {
    for (red, count) in [(1.0, 7), (0.75, 7), (0.5, 6)] {
        let sparks = VfxEvent::Dots {
            color: Color::srgb(1.0, red, 0.3 * red),
            pos,
            spread: Vec2::splat(4.0),
            force: 200.0,
            vel,
            count,
        };
        emit_vfx(&mut fb.vfx, sparks);
    }
}

fn drop_gibs(fb: &mut PlayerFeedback, pos: Vec2, vel: Vec2) {
    let gibs = VfxEvent::DoodadGibs {
        doodad: Breakable::SawBlade,
        pos,
        force: Vec2::new(50.0, 100.0),
        vel: vel + Vec2::new(0.0, 50.0),
    };
    emit_vfx(&mut fb.vfx, gibs);
}

/// The solid cells that a circle touches.
fn cells_near(grid: &TerrainGrid, at: Vec2, radius: f32) -> Vec<(i32, i32)> {
    let cells = |at: f32| cell_of(at - radius)..=cell_of(at + radius);
    let all = cells(at.y).flat_map(|row| cells(at.x).map(move |col| (col, row)));
    let is_near = |&(col, row): &(i32, i32)| {
        let block = Vec2::new(col as f32, row as f32) * TILE;
        let gap = ((at - block).abs() - TILE * 0.5).max(Vec2::ZERO);
        gap.length() <= radius && grid.is_solid(col, row)
    };
    all.filter(is_near).collect()
}

/// The blows to the blades.
pub fn strike_saw_blades(mut blows: Blows, mut blades: Query<(Entity, &mut SawBlade, &Transform)>) {
    let mut blades: Vec<_> = blades.iter_mut().collect();
    let shells: Vec<Shell> = (blades.iter())
        .map(|(_, saw, tf)| Shell {
            center: tf.translation.truncate(),
            half: Vec2::ZERO,
            round: saw.radius(),
        })
        .collect();
    for (i, damage) in blows.at(&shells) {
        let (entity, saw, _) = &mut blades[i];
        let at = shells[i].center;
        if saw.take(&mut blows.fb.sfx, at, damage) {
            saw.shatter(&mut blows.commands, &mut blows.fb, *entity, at);
        }
    }
}

/// `SawBlade.Update`, and `Doodad.Collapse` of the holders.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_saw_blades(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bodies: Query<(&mut MookCorpse, &Transform)>,
    mut blades: Query<
        (Entity, &mut SawBlade, &mut Transform, &mut Sprite),
        (
            Without<Mook>,
            Without<MookCorpse>,
            Without<Player>,
            Without<ParallaxCamera>,
        ),
    >,
    holders: Query<(Entity, &SawHolder, &Transform), Without<SawBlade>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, holder, tf) in &holders {
        if holder
            .block
            .is_none_or(|(col, row)| grid.is_solid(col, row))
        {
            continue;
        }
        commands.entity(entity).try_despawn();
        drop_gibs(&mut fb, tf.translation.truncate(), Vec2::ZERO);
        if blades
            .get(holder.blade)
            .is_ok_and(|(_, saw, ..)| !saw.is_loose)
        {
            commands.entity(holder.blade).try_despawn();
        }
    }

    let sprites = sprites.as_deref();
    let heroes = hero.all_feet();
    let view = cameras.single().ok();
    let mut digs = vec![];
    for (entity, mut saw, mut tf, mut sprite) in &mut blades {
        tf.rotate_z((-saw.spin * dt).to_radians());
        let mut at = tf.translation.truncate();
        let is_in_sight = view.is_none_or(|camera| {
            let away = (at - camera.translation.truncate()).abs();
            away.cmple(view_half(camera) + SIGHT_MARGIN).all()
        });
        if !saw.is_loose && !is_in_sight {
            continue;
        }
        saw.spark_delay -= dt;
        if saw.is_loose {
            at = saw.roll(&grid, &mut fb, at, dt);
            (tf.translation.x, tf.translation.y) = (at.x, at.y);
        }
        saw.tick -= dt;
        if saw.tick >= 0.0 {
            continue;
        }
        saw.tick = FRAME;

        let side = saw.side;
        if saw.is_loose {
            let cell = Vec2::new(cell_of(at.x) as f32, cell_of(at.y) as f32);
            let point = at + Vec2::new(10.0 * side, 0.0);
            let mut strikes = false;
            for (col, row) in cells_near(&grid, point, DIG_REACH) {
                strikes = true;
                let block = Vec2::new(col as f32, row as f32) * TILE;
                let (col, row) = (col as usize, row as usize);
                damage_single_cell(&mut grid, &mut fb, col, row, block, DIG_DAMAGE);
            }
            digs.push((entity, point));
            let mut breaks = cell.distance(saw.from) > RANGE;
            if strikes {
                spark(&mut fb, at + Vec2::new(16.0, 0.0), Vec2::new(0.0, -200.0));
                emit_sfx(&mut fb.sfx, Sfx::SawGrind);
                saw.spin *= 0.9;
                if saw.has_bounced && saw.last_wall.distance(at) > 12.0 {
                    saw.last_wall = at;
                    saw.walls -= 1;
                    let near = cells_near(&grid, at, STEEL_REACH);
                    breaks |= saw.walls == 0
                        || near.iter().any(|&(col, row)| {
                            let raw = grid.raw(col, row);
                            raw != 0 && grid.health_of(raw) == 0
                        });
                }
            }
            if breaks {
                saw.shatter(&mut commands, &mut fb, entity, at);
                continue;
            }
        }

        let splash = |pos: Vec2, count: u8, vel: Vec2| VfxEvent::Blood {
            kind: MookKind::Regular,
            pos,
            count,
            force: 60.0,
            vel: vel * side,
        };
        if saw.wet > 0.03 {
            saw.wet -= saw.wet * dt * 4.0;
            let which = (chance(time.elapsed_secs() + at.x) * 4.0) as usize;
            let way = [Vec2::NEG_X, Vec2::X, Vec2::Y, Vec2::NEG_Y][which.min(3)];
            let speed = 250.0 * saw.wet.clamp(0.5, 1.2);
            let vel = Vec2::new(way.y, -way.x) * speed;
            let count = saw.wet.min(5.0) as u8;
            emit_vfx(&mut fb.vfx, splash(at + way * 10.0, count, vel));
        }
        let damage = if saw.is_loose { 5 } else { 1 };
        for ((middle, reach, force), (place, spurt)) in ZONES.into_iter().zip(SPURTS) {
            let point = at + middle;
            // The first zones push up and down, the last ones to the sides.
            let force = force * side;
            let is_near = |kind: MookKind, feet: Vec2| {
                unit_in_reach(point, Vec2::splat(reach), feet, kind.unit_size())
            };
            let mut cuts = strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites,
                &mut mooks,
                &heroes,
                (damage, force),
                is_near,
            );
            for (mut body, tf) in &mut bodies {
                if is_near(body.kind, body.feet(tf)) {
                    body.strike(damage, force);
                    cuts = true;
                }
            }
            if !cuts {
                continue;
            }
            saw.redden();
            let sound = if saw.is_loose {
                Sfx::SawLooseCut
            } else {
                Sfx::SawCut
            };
            emit_sfx(&mut fb.sfx, sound);
            emit_vfx(&mut fb.vfx, splash(at + place, 5, spurt));
        }
        sprite.rect = Some(frame_rect(saw.look, 0, 32.0));
    }

    // `DamageGround` of one blade strikes the others.
    for (digger, point) in digs {
        for (entity, mut saw, tf, _) in &mut blades {
            let at = tf.translation.truncate();
            let is_near = entity != digger && at.distance(point) <= DIG_REACH + saw.radius();
            if is_near && saw.take(&mut fb.sfx, at, DIG_DAMAGE) {
                saw.shatter(&mut commands, &mut fb, entity, at);
            }
        }
    }
}

/// `idleSound`: the loudest of the blades on their holders.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn hum_saw_blades(
    mut commands: Commands,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    fb: PlayerFeedback,
    time: Res<Time>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    blades: Query<(&SawBlade, &Transform)>,
    mut hums: Query<(Entity, Option<&mut AudioSink>), With<SawHum>>,
) {
    let Some(bank) = bank else {
        return;
    };
    if blades.is_empty() {
        for (hum, _) in &hums {
            commands.entity(hum).try_despawn();
        }
        return;
    }
    if hums.is_empty() {
        commands.spawn((
            AudioPlayer::new(
                bank.clip(usize::from(bro_audio::WORLD_SAW_HUM[0]))
                    .unwrap_or_default(),
            ),
            PlaybackSettings::LOOP.with_volume(Volume::SILENT),
            SawHum,
        ));
        return;
    }
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    let mut volume = 0.0_f32;
    if let (Ok(camera), Some(_)) = (cameras.single(), enemy_step(&fb, &time)) {
        for (saw, tf) in blades.iter().filter(|(saw, _)| !saw.is_loose) {
            let far = tf
                .translation
                .truncate()
                .distance(camera.translation.truncate());
            let near = 1.0 - ((far - HUM_NEAR) / (HUM_FAR - HUM_NEAR)).clamp(0.0, 1.0);
            volume = volume.max(near * if saw.side < 0.0 { 0.2 } else { 0.02 });
        }
    }
    for (_, sink) in &mut hums {
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(volume * scale));
        }
    }
}
