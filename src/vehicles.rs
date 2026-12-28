//! What the vehicles of the enemies have in common (`Tank`, `PolymorphicAI`).

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::audio::{Sfx, SoundBank, emit_sfx};
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, PureEvil, feet_of, unit_in_reach, wall_ahead,
};
use crate::drill_carrier::ground_below;
use crate::flame_worm::strike_all;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::{damage_ground_range, damage_single_cell};
use crate::player::{
    ActiveSpecialBuffs, EnemyExplosion, Player, PlayerFeedback, SPRITE_OFFSET_Y, TERRAIN_HALF,
};
use crate::save::GameSettings;
use crate::terrain::{
    OneWayPlatform, OneWayPlatforms, TerrainGrid, move_and_collide, standing_on_one_way_platform,
};
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::Villager;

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
/// `Tank.GetGroundHeight`, from the left ray to the right one.
const RAYS: [f32; 4] = [-24.0, -8.0, 8.0, 24.0];
/// `delayDestroyTime`: it does not break the ground at first.
const LIGHT_TIME: f32 = 4.0;
/// `ShakeBeforeFalling`.
pub const SHAKE_TIME: f32 = 0.3;
/// `Tank.Land`: from which speed on a fall does which damage.
const FALLS: [(f32, i32); 3] = [(500.0, 90), (340.0, 40), (210.0, 15)];
const SOFT_FALL_DAMAGE: i32 = 5;
/// `RunHitUnits`: from which speed on it crushes the enemies, and the hero too.
const CRUSH_SPEEDS: [f32; 2] = [70.0, 220.0];
const CRUSH_UNITS: i32 = 20;
const CRUSH_AT: Vec2 = Vec2::new(0.0, -8.0);
const CRUSH_REACH: [Vec2; 2] = [Vec2::splat(21.0), Vec2::new(18.0, 2.0)];
/// `CrushGroundAbove`.
const HEAD_AT: [Vec2; 2] = [Vec2::new(-16.0, 32.0), Vec2::new(16.0, 32.0)];
const HEAD_REACH: f32 = 17.0;
const HEAD_DAMAGE: i32 = 10;
/// `widthAgainstTerrain`.
const BUMPER: f32 = 32.0;
/// The rays of `Tank.ConstrainToBlocks`, and whether the vehicle crushes what the
/// ray hits.
const WALL_RAYS: [(f32, bool); 2] = [(22.0, false), (8.0, true)];
const CRUSH_DAMAGE: i32 = 5;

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

/// How a `Tank` rolls, stands, and falls.
#[derive(Debug, Clone)]
pub struct Chassis {
    pub vel: Vec2,
    pub is_grounded: bool,
    /// `settled`: it has not begun to fall.
    pub is_settled: bool,
    shake: f32,
    light: f32,
}

impl Default for Chassis {
    fn default() -> Self {
        Self {
            vel: Vec2::ZERO,
            is_grounded: true,
            is_settled: true,
            shake: 0.0,
            light: LIGHT_TIME,
        }
    }
}

impl Chassis {
    /// `Tank.RunMovement` and `ConstrainToBlocks`.
    pub fn roll(&self, feet: &mut Vec2, grid: &mut TerrainGrid, fb: &mut PlayerFeedback, dt: f32) {
        if self.vel.x == 0.0 {
            return;
        }
        let (side, mut step) = (self.vel.x.signum(), self.vel.x.abs() * dt);
        let wall = WALL_RAYS.iter().find_map(|&(height, crushes)| {
            let from = *feet + Vec2::new(0.0, height);
            let (col, row) = wall_ahead(grid, from, side, BUMPER + step)?;
            Some((col, row, crushes))
        });
        if let Some((col, row, crushes)) = wall {
            let wall = Vec2::new(col as f32, row as f32) * TILE;
            let room = (wall.x - feet.x) * side - TILE * 0.5 - BUMPER;
            step = room.clamp(0.0, step);
            if crushes {
                damage_single_cell(grid, fb, col as usize, row as usize, wall, CRUSH_DAMAGE);
            }
        }
        feet.x += side * step;
    }

    /// `DamageGroundBelow`.
    fn press(&mut self, footing: &Footing<4>, grid: &mut TerrainGrid, fb: &mut PlayerFeedback) {
        if self.light > 0.0 {
            return;
        }
        if footing.bears.contains(&true) {
            self.vel.y = 0.0;
        }
        footing.press(footing.bears, grid, fb);
    }

    /// `Tank.RunStanding`. Returns how far it shakes to the side, and the damage of
    /// a landing.
    pub fn stand(
        &mut self,
        feet: &mut Vec2,
        grid: &mut TerrainGrid,
        fb: &mut PlayerFeedback,
        dt: f32,
    ) -> (f32, i32) {
        self.light -= dt;
        if self.shake > 0.0 {
            self.shake -= dt;
            self.is_settled = false;
            return ((self.shake * 60.0).sin() * 1.5, 0);
        }
        let footing = Footing::feel(grid, *feet, RAYS);
        if footing.bears.iter().filter(|bears| !**bears).count() >= 2 {
            self.press(&footing, grid, fb);
        }
        self.is_grounded = feet.y <= footing.ground && self.vel.y <= 0.0;
        if self.is_grounded {
            return (0.0, 0);
        }
        if self.is_settled {
            self.is_settled = false;
            self.shake = SHAKE_TIME;
            return (0.0, 0);
        }
        self.vel.y -= GRAVITY * dt;
        feet.y += self.vel.y * dt;
        if feet.y > footing.ground {
            return (0.0, 0);
        }
        feet.y = footing.ground;
        (0.0, self.land(&footing, grid, fb))
    }

    /// `Tank.Land`.
    fn land(
        &mut self,
        footing: &Footing<4>,
        grid: &mut TerrainGrid,
        fb: &mut PlayerFeedback,
    ) -> i32 {
        let hard = FALLS.iter().find(|(from, _)| -self.vel.y > *from);
        if hard.is_some() {
            self.press(footing, grid, fb);
        } else {
            self.is_settled = true;
        }
        self.vel.y = 0.0;
        emit_sfx(&mut fb.sfx, Sfx::CarLand);
        if let Some(camera) = fb.shake.as_deref_mut() {
            camera.add(0.3);
        }
        hard.map_or(SOFT_FALL_DAMAGE, |(_, damage)| *damage)
    }

    /// `Tank.RunHitUnits` and `CrushGroundAbove`.
    #[allow(clippy::too_many_arguments)]
    pub fn crush(
        &self,
        feet: Vec2,
        commands: &mut Commands,
        grid: &mut TerrainGrid,
        fb: &mut PlayerFeedback,
        enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
        sprites: Option<&DoodadSprites>,
        mooks: &mut Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
        hero: Option<Vec2>,
    ) {
        if self.vel.y > 10.0 {
            for at in HEAD_AT {
                damage_ground_range(grid, fb, feet + at, HEAD_REACH, HEAD_DAMAGE);
            }
        }
        if self.vel.y < -CRUSH_SPEEDS[0] {
            let is_fast = self.vel.y < -CRUSH_SPEEDS[1];
            let reach = CRUSH_REACH[usize::from(is_fast)];
            strike_all(
                commands,
                fb,
                enemy_booms,
                sprites,
                mooks,
                hero.filter(|_| is_fast),
                (CRUSH_UNITS, Vec2::new(0.0, self.vel.y)),
                |kind, prey| unit_in_reach(feet + CRUSH_AT, reach, prey, kind.unit_size()),
            );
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

impl Roofs {
    /// The ledges of a thing at `at`: the left and the right end, and the top.
    pub fn over(at: Vec2, ledges: &[[f32; 3]]) -> Self {
        let lay = |&[left, right, top]: &[f32; 3]| OneWayPlatform {
            min_x: at.x + left,
            max_x: at.x + right,
            top: at.y + top,
            is_floor: false,
        };
        Self(ledges.iter().map(lay).collect())
    }
}

/// A roof as it was in the last frame.
pub struct LaidRoof {
    id: (Entity, usize),
    roof: OneWayPlatform,
    owner_x: f32,
}

/// The hero on a roof goes along with it, and keeps a part of its speed when he
/// leaves it (`ShiftUnitWithParent`). The others ride on floors only.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn ride_roofs(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    platforms: Option<ResMut<OneWayPlatforms>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut laid: Local<Vec<LaidRoof>>,
    mut ride: Local<Vec2>,
    owners: Query<(Entity, &Roofs, &Transform), Without<Player>>,
    mut heroes: Query<(&mut Player, &mut Transform)>,
    mut others: Query<
        (&mut Transform, Option<&MookExtra>, Option<&MookCorpse>),
        (
            Or<(With<Mook>, With<MookCorpse>, With<PureEvil>, With<Villager>)>,
            Without<Player>,
            Without<Roofs>,
        ),
    >,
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
    let shift_below = |feet: Vec2, only_floors: bool| {
        let bears = |roof| {
            standing_on_one_way_platform(&[roof], feet, TERRAIN_HALF.x, only_floors).is_some()
        };
        let old = before.iter().find(|old| bears(old.roof))?;
        let new = laid.iter().find(|new| new.id == old.id)?;
        // A turret changes sides on a tank that turns, but nobody moves with it.
        let aside = new.owner_x - old.owner_x;
        Some(Vec2::new(aside, new.roof.top - old.roof.top))
    };
    for (mut tf, extra, corpse) in &mut others {
        let kind = extra.map(|ex| ex.kind).or(corpse.map(|corpse| corpse.kind));
        let up = kind.map_or(SPRITE_OFFSET_Y, |kind| kind.frame_dims().2);
        let feet = feet_of(&tf, up);
        if let Some(shift) = shift_below(feet, true).filter(|shift| *shift != Vec2::ZERO) {
            let (moved, ..) = move_and_collide(&grid, feet, TERRAIN_HALF, shift);
            (tf.translation.x, tf.translation.y) = (moved + Vec2::Y * up).into();
        }
    }
    let Ok((mut hero, mut tf)) = heroes.single_mut() else {
        return;
    };
    let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
    if let Some(shift) = shift_below(feet, !hero.grounded) {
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
