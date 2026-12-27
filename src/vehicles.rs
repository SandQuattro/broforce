//! What the vehicles of the enemies have in common (`Tank`, `PolymorphicAI`).

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::audio::{Sfx, SoundBank, emit_sfx};
use crate::doodads::{DoodadSprites, Mook, MookExtra, unit_in_reach};
use crate::drill_carrier::ground_below;
use crate::flame_worm::strike_all;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::damage_single_cell;
use crate::player::{
    ActiveSpecialBuffs, EnemyExplosion, Player, PlayerFeedback, SPRITE_OFFSET_Y, TERRAIN_HALF,
};
use crate::save::GameSettings;
use crate::terrain::{
    OneWayPlatform, OneWayPlatforms, TerrainGrid, move_and_collide, standing_on_one_way_platform,
};
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

pub const GRAVITY: f32 = 800.0;
/// A vehicle that fell out of the map ends here.
pub const OUT_OF_MAP: f32 = -100.0;
/// `lastDamageTime`.
const BLOW_PAUSE: f32 = 0.096;
/// `MakeEffectsDeath`.
const BLAST_DAMAGE: i32 = 12;
const BLAST_REACH: Vec2 = Vec2::new(48.0, 32.0);
const BLAST_LIFT: f32 = 200.0;

/// The rays of `GetGroundHeight`.
const RAY_HEIGHT: f32 = 6.0;
const RAY_LENGTH: f32 = 64.0;
/// The ground bears a vehicle when it is less than this below it.
const SLACK: f32 = 9.0;
const NO_GROUND: f32 = -200.0;
const PRESS_DAMAGE: i32 = 5;

/// `DoIdleThink`: it waits before and after every look around.
const FIRST_LOOK: f32 = 0.4;
const LOOK_PAUSE: f32 = 0.8;
/// How far beyond the picture a driver thinks (`PolymorphicAI.Update`).
pub const THINK_MARGIN: Vec2 = Vec2::splat(128.0);

/// `Tank.Damage`: soon after a blow the next ones do only 1 damage.
#[derive(Debug, Clone)]
pub struct Armor {
    pub hp: i32,
    rest: f32,
}

impl Armor {
    pub fn new(hp: i32) -> Self {
        Self { hp, rest: 0.0 }
    }

    pub fn cool(&mut self, dt: f32) {
        self.rest -= dt;
    }

    pub fn take(&mut self, damage: i32) {
        if self.rest > 0.0 {
            self.hp -= damage.min(1);
        } else {
            self.rest = BLOW_PAUSE;
            self.hp -= damage;
        }
    }
}

/// `Tank.MakeEffectsDeath`: it hurts only the other enemies.
pub fn blow_up(
    commands: &mut Commands,
    fb: &mut PlayerFeedback,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<&DoodadSprites>,
    mooks: &mut Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    at: Vec2,
) {
    let force = (BLAST_REACH, BLAST_LIFT);
    blow_up_around(commands, fb, enemy_booms, sprites, mooks, at, force);
}

/// The same with another reach and another speed to throw the enemies up.
pub fn blow_up_around(
    commands: &mut Commands,
    fb: &mut PlayerFeedback,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<&DoodadSprites>,
    mooks: &mut Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    at: Vec2,
    (reach, lift): (Vec2, f32),
) {
    let blow = (BLAST_DAMAGE, Vec2::new(0.0, lift));
    strike_all(
        commands,
        fb,
        enemy_booms,
        sprites,
        mooks,
        None,
        blow,
        |kind, feet| unit_in_reach(at, reach, feet, kind.unit_size()),
    );
    let blast = VfxEvent::Explosion {
        pos: at + Vec2::new(0.0, 12.0),
        radius: 24.0,
    };
    emit_vfx(&mut fb.vfx, blast);
    emit_sfx(&mut fb.sfx, Sfx::Explosion);
}

/// Where the rays of `GetGroundHeight` meet the ground below a truck.
pub struct Footing<const N: usize> {
    cols: [i32; N],
    pub tops: [Option<f32>; N],
    /// `groundHeight`.
    pub ground: f32,
    /// The rays whose ground bears the truck.
    pub bears: [bool; N],
}

impl<const N: usize> Footing<N> {
    pub fn feel(grid: &TerrainGrid, feet: Vec2, rays: [f32; N]) -> Self {
        let tops = rays.map(|side| {
            let from = feet + Vec2::new(side, RAY_HEIGHT);
            ground_below(grid, from, RAY_LENGTH)
        });
        let highest = tops.iter().flatten().copied().reduce(f32::max);
        Self {
            cols: rays.map(|side| cell_of(feet.x + side)),
            tops,
            ground: highest.unwrap_or(NO_GROUND),
            bears: tops.map(|top| top.is_some_and(|top| top > feet.y - SLACK)),
        }
    }

    /// `DamageGroundBelow`.
    pub fn press(&self, pressed: [bool; N], grid: &mut TerrainGrid, fb: &mut PlayerFeedback) {
        for i in 0..N {
            let Some(top) = self.tops[i].filter(|_| pressed[i]) else {
                continue;
            };
            let (col, row) = (self.cols[i], cell_of(top - 1.0));
            let block = Vec2::new(col as f32, row as f32) * TILE;
            damage_single_cell(grid, fb, col as usize, row as usize, block, PRESS_DAMAGE);
        }
    }
}

/// Whether a place is in the picture or at most `margin` away from it.
pub fn is_near(view: &Transform, at: Vec2, margin: Vec2) -> bool {
    let away = (at - view.translation.truncate()).abs();
    away.cmple(view_half(view) + margin).all()
}

/// The time up to the next look of a driver who waits for the hero.
#[derive(Debug, Clone, PartialEq)]
pub struct Lookout(f32);

impl Default for Lookout {
    fn default() -> Self {
        Self(FIRST_LOOK)
    }
}

impl Lookout {
    /// `LookForEnemy`: true when he sets out.
    pub fn sets_out(&mut self, feet: Vec2, view: &Transform, margin: Vec2, dt: f32) -> bool {
        if !is_near(view, feet, THINK_MARGIN) {
            return false;
        }
        self.0 -= dt;
        if self.0 > 0.0 {
            return false;
        }
        self.0 += LOOK_PAUSE;
        is_near(view, feet + Vec2::new(0.0, 16.0), margin)
    }
}

/// The platforms on top of something that moves, in the order of its own.
#[derive(Component, Debug, Clone, Default)]
pub struct Roofs(pub Vec<OneWayPlatform>);

/// A roof as it was in the last frame.
pub struct LaidRoof {
    id: (Entity, usize),
    roof: OneWayPlatform,
    owner_x: f32,
}

/// The hero on a roof goes along with it, and keeps a part of its speed when he
/// leaves it (`ShiftUnitWithParent`).
#[allow(clippy::too_many_arguments)]
pub fn ride_roofs(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    platforms: Option<ResMut<OneWayPlatforms>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut laid: Local<Vec<LaidRoof>>,
    mut ride: Local<Vec2>,
    owners: Query<(Entity, &Roofs, &Transform), Without<Player>>,
    mut heroes: Query<(&mut Player, &mut Transform)>,
) {
    let Some(mut platforms) = platforms else {
        return;
    };
    if owners.is_empty() && laid.is_empty() {
        return;
    }
    let before = std::mem::take(&mut *laid);
    for (owner, Roofs(roofs), tf) in &owners {
        laid.extend(roofs.iter().enumerate().map(|(i, roof)| LaidRoof {
            id: (owner, i),
            roof: *roof,
            owner_x: tf.translation.x,
        }));
    }
    let mut old = before.iter().map(|old| old.roof).collect();
    platforms.lay(&mut old, laid.iter().map(|new| new.roof));
    let Ok((mut hero, mut tf)) = heroes.single_mut() else {
        return;
    };
    let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
    let is_below = |roof: &OneWayPlatform| {
        standing_on_one_way_platform(&[*roof], feet, TERRAIN_HALF.x, !hero.grounded).is_some()
    };
    let old = before.iter().find(|old| is_below(&old.roof));
    let new = old.and_then(|old| laid.iter().find(|new| new.id == old.id));
    if let (Some(old), Some(new)) = (old, new) {
        // A turret changes sides on a tank that turns, but nobody moves with it.
        let aside = new.owner_x - old.owner_x;
        let shift = Vec2::new(aside, new.roof.top - old.roof.top);
        let (moved, ..) = move_and_collide(&grid, feet, TERRAIN_HALF, shift);
        (tf.translation.x, tf.translation.y) = (moved + Vec2::Y * SPRITE_OFFSET_Y).into();
        *ride = shift / time.delta_secs().max(f32::EPSILON);
    } else {
        let left = std::mem::take(&mut *ride);
        if left.x != 0.0 {
            hero.vel.y += left.y;
            if let Some(buffs) = buffs.as_deref_mut() {
                buffs.blast_x += left.x * 0.5;
            }
        }
    }
}

/// `engineAudio`: a clip of the bank, its volume and pitch, and the distances at
/// which it begins to fade and is silent.
#[derive(Component, Debug, Clone)]
pub struct Engine {
    pub clip: u16,
    pub volume: f32,
    pub pitch: f32,
    pub near: f32,
    pub far: f32,
    pub runs: bool,
}

/// `Tank.PlayRollingClip`.
#[allow(clippy::type_complexity)]
pub fn sound_engines(
    mut commands: Commands,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut engines: Query<(
        Entity,
        &Engine,
        &Transform,
        Has<AudioPlayer>,
        Option<&mut AudioSink>,
    )>,
) {
    let (Some(bank), Ok(camera)) = (bank, cameras.single()) else {
        return;
    };
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    for (entity, engine, tf, sounds, sink) in &mut engines {
        if !engine.runs {
            if sounds {
                let mut vehicle = commands.entity(entity);
                vehicle.remove::<(AudioPlayer, PlaybackSettings, AudioSink)>();
            }
            continue;
        }
        let far = (tf.translation - camera.translation).truncate().length();
        let near = 1.0 - ((far - engine.near) / (engine.far - engine.near)).clamp(0.0, 1.0);
        let volume = Volume::Linear(engine.volume * near * scale);
        if let Some(mut sink) = sink {
            sink.set_volume(volume);
            sink.set_speed(engine.pitch);
        } else if !sounds {
            let clip = bank.bank[usize::from(engine.clip)].clone();
            let settings = PlaybackSettings::LOOP.with_volume(volume);
            commands
                .entity(entity)
                .insert((AudioPlayer::new(clip), settings.with_speed(engine.pitch)));
        }
    }
}
