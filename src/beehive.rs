//! Beehives (`DoodadBeehive`): one that is disturbed falls and bursts, and its
//! bees hunt the nearest unit, friend or foe (`RealisticAngryBeeSimulator`).

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, SoundBank, camera_sound_falloff, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::coop::PlayerSlot;
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, Z_DOODAD, batter_mook, feet_of,
    unit_in_reach,
};
use crate::flame_worm::{enemy_step, strike_hero};
use crate::hanging::{cell_of, chance};
use crate::level::{BiomeTheme, Doodad, LevelData};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Flee, PlayerFeedback, emit_panic};
use crate::save::GameSettings;
use crate::terrain::TerrainGrid;
use crate::vfx::{Breakable, VfxEvent, emit_vfx};

const Z_HIVE: f32 = Z_DOODAD + 0.31;
/// In front of the heroes and the enemies, behind the effects.
const Z_BEE: f32 = -78.0;

const HEALTH: i32 = 1;
/// `collapseHealthPoint`.
const BURSTS_AT: i32 = -100;
/// `shakeTime` after `Disturb`, and that under the feet of the hero.
const SHAKE_TIME: f32 = 0.35;
const STEP_SHAKE_TIME: f32 = 0.5;
const FALL_ACCEL: f32 = 1000.0;
const MAX_FALL: f32 = 1200.0;
/// `bounceThreshold`.
const BOUNCE_SPEED: f32 = 200.0;
/// It ends here when it falls out of the map.
const OUT_OF_MAP: f32 = -44.0;
/// Where the rope begins, and how far up it looks for a block.
const ROPE_FROM: f32 = 6.0;
const ROPE_REACH: i32 = 39;
const ROPE_COLOR: Color = Color::srgb(0.38, 0.263, 0.145);
const HONEY: Color = Color::srgb(0.855, 0.659, 0.169);

/// `RealisticAngryBeeSimulator.life`.
const SWARM_LIFE: f32 = 7.0;
/// The bees go out one by one in the end.
const LAST_TIME: f32 = 2.0;
const SWARM_SPEED: f32 = 120.0;
const SEARCH_TIME: f32 = 2.0;
/// `speedM` of an angry one.
const ANGER: f32 = 3.0;

/// The bees that fly around the hive, and those that come out of it.
const HOMES: [Vec2; 18] = [
    Vec2::new(4.0, 0.17),
    Vec2::new(-2.26, 6.43),
    Vec2::new(-4.32, -2.85),
    Vec2::new(-2.26, 0.17),
    Vec2::new(4.0, -3.32),
    Vec2::new(4.0, 6.43),
    Vec2::new(0.8, 2.43),
    Vec2::new(-1.62, -4.88),
    Vec2::new(-5.9, 1.28),
    Vec2::new(4.86, 2.68),
    Vec2::new(-1.05, 3.77),
    Vec2::new(1.21, -2.07),
    Vec2::new(1.35, 3.84),
    Vec2::new(-1.07, -3.48),
    Vec2::new(-5.36, 2.68),
    Vec2::new(5.4, 4.09),
    Vec2::new(-0.5, 5.18),
    Vec2::new(1.76, -0.67),
];
const CALM_BEES: usize = 6;

/// The hive, and after it has burst the swarm.
#[derive(Component)]
pub struct Beehive {
    /// The middle of the hive or of the swarm.
    pub pos: Vec2,
    hp: i32,
    state: State,
    rope: Option<Rope>,
    /// Time to the next drop of honey.
    drip: f32,
}

struct Rope {
    entity: Entity,
    length: f32,
    /// `attachedBlock`.
    block: (i32, i32),
}

enum State {
    Hangs,
    Shakes(f32),
    /// With this vertical speed.
    Falls(f32),
    Swarms(Swarm),
}

struct Swarm {
    life: f32,
    target: Vec2,
    /// `closestUnit` and `foundUnits`.
    prey: Option<Prey>,
    found: Vec<Prey>,
    search: f32,
    /// `panicCounter` and `panicCount`.
    sting: f32,
    stings: i32,
}

#[derive(Clone, Copy, PartialEq)]
enum Prey {
    Hero(PlayerSlot),
    Mook(Entity),
}

#[derive(Component)]
pub struct HiveRope;

/// `RealisticFlySimulatorClass`.
#[derive(Component)]
pub struct Bee {
    hive: Entity,
    home: Vec2,
    at: Vec2,
    vel: Vec2,
    pull: f32,
    age: f32,
    /// `lonelyLife`.
    last: f32,
}

/// The first of `hangingDoodads` in every theme but Hell.
pub fn is_beehive(level: &LevelData, d: &Doodad) -> bool {
    d.dtype == 29 && d.variation == 0 && level.biome_theme() != BiomeTheme::Hell
}

/// `FirstFrame` ties the rope to the block above.
pub fn hang_beehive(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    pos: Vec2,
) {
    let (col, row) = (cell_of(pos.x), cell_of(pos.y));
    let mut above = (row + 1..row + ROPE_REACH).map(|row| (col, row));
    let block = above.find(|&(col, row)| grid.is_solid(col, row));
    let rope = block.map(|block| {
        let from = pos.y + ROPE_FROM;
        let length = block.1 as f32 * TILE - TILE * 0.5 - from;
        let sprite = Sprite {
            image: sprites.beehive_rope.clone(),
            rect: Some(Rect::new(0.0, 0.0, 1.0, length)),
            custom_size: Some(Vec2::new(2.0, length)),
            ..default()
        };
        let at = Transform::from_xyz(pos.x, from + length * 0.5, Z_HIVE - 0.01);
        let entity = commands.spawn((HiveRope, sprite, at)).id();
        Rope {
            entity,
            length,
            block,
        }
    });
    let hive = Beehive {
        pos,
        hp: HEALTH,
        state: State::Hangs,
        rope,
        drip: 1.0,
    };
    let sprite = Sprite {
        image: sprites.beehive.clone(),
        rect: Some(Rect::new(0.0, 76.0, 16.0, 92.0)),
        ..default()
    };
    let at = Transform::from_translation(pos.extend(Z_HIVE));
    let hive = commands
        .spawn((hive, sprite, at, Visibility::Inherited))
        .id();
    for (i, home) in HOMES.into_iter().enumerate() {
        let seed = pos.x + i as f32;
        let stray = Vec2::new(chance(seed), chance(seed + 0.5)) * 20.0 - 10.0;
        let at = pos + home + stray;
        let bee = Bee {
            hive,
            home,
            at,
            vel: Vec2::ZERO,
            pull: 10.0,
            age: 0.0,
            last: 0.1 + 2.0 * chance(seed + 0.7),
        };
        let look = if i < CALM_BEES {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        commands.spawn((
            bee,
            Sprite::from_color(Color::BLACK, Vec2::ONE),
            Transform::from_translation(at.round().extend(Z_BEE + i as f32 * 1e-3)),
            look,
        ));
    }
}

impl Beehive {
    pub fn is_whole(&self) -> bool {
        !matches!(self.state, State::Swarms(_))
    }

    /// `Disturb` and `DetachRope`.
    fn disturb(
        &mut self,
        commands: &mut Commands,
        fb: &mut PlayerFeedback,
        grid: &mut TerrainGrid,
        time: f32,
    ) {
        let below = (cell_of(self.pos.x), cell_of(self.pos.y) - 1);
        if !matches!(self.state, State::Hangs) || grid.is_solid(below.0, below.1) {
            return;
        }
        self.state = State::Shakes(time);
        emit_sfx(&mut fb.sfx, Sfx::SlabShake);
        self.untie(commands, fb);
    }

    fn untie(&mut self, commands: &mut Commands, fb: &mut PlayerFeedback) {
        let Some(rope) = self.rope.take() else {
            return;
        };
        commands.entity(rope.entity).try_despawn();
        for i in (0..rope.length as usize).step_by(2) {
            let bit = VfxEvent::Dots {
                color: ROPE_COLOR,
                pos: self.pos + Vec2::new(0.0, ROPE_FROM + i as f32),
                spread: Vec2::splat(0.1),
                force: 6.0,
                vel: Vec2::Y,
                count: 1,
            };
            emit_vfx(&mut fb.vfx, bit);
        }
    }

    /// `Collapse`: the bees come out.
    fn burst(&mut self, commands: &mut Commands, fb: &mut PlayerFeedback, grid: &mut TerrainGrid) {
        self.untie(commands, fb);
        grid.caged
            .remove(&(cell_of(self.pos.x), cell_of(self.pos.y)));
        let gibs = VfxEvent::DoodadGibs {
            doodad: Breakable::Beehive,
            pos: self.pos,
            force: Vec2::new(140.0, 170.0),
            vel: Vec2::new(0.0, 140.0),
        };
        emit_vfx(&mut fb.vfx, gibs);
        let honey = VfxEvent::Dots {
            color: HONEY,
            pos: self.pos,
            spread: Vec2::splat(6.0),
            force: 130.0,
            vel: Vec2::new(0.0, 100.0),
            count: 140,
        };
        emit_vfx(&mut fb.vfx, honey);
        emit_sfx(&mut fb.sfx, Sfx::BeehiveBurst);
        let cell = Vec2::new(cell_of(self.pos.x) as f32, cell_of(self.pos.y) as f32);
        self.state = State::Swarms(Swarm {
            life: SWARM_LIFE,
            target: cell * TILE + Vec2::new(0.0, 5.0),
            prey: None,
            found: vec![],
            search: 0.0,
            sting: 0.1,
            stings: 0,
        });
    }
}

/// The blows to the hives.
pub fn strike_beehives(
    mut blows: Blows,
    mut grid: ResMut<TerrainGrid>,
    mut hives: Query<&mut Beehive>,
) {
    let mut hives: Vec<_> = hives.iter_mut().filter(|hive| hive.is_whole()).collect();
    let shell = |hive: &Mut<Beehive>| Shell {
        center: hive.pos,
        half: Vec2::splat(6.0),
        round: 0.0,
    };
    let shells: Vec<Shell> = hives.iter().map(shell).collect();
    for (i, damage) in blows.at(&shells) {
        let (hive, commands, fb) = (&mut hives[i], &mut blows.commands, &mut blows.fb);
        if !hive.is_whole() {
            continue;
        }
        let shakes = damage > hive.hp;
        hive.hp -= damage;
        if hive.hp <= BURSTS_AT {
            hive.burst(commands, fb, &mut grid);
        } else if shakes {
            hive.disturb(commands, fb, &mut grid, SHAKE_TIME);
        }
    }
}

/// `FallingBlock.Update` and `RealisticAngryBeeSimulator.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_beehives(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut hives: Query<
        (Entity, &mut Beehive, &mut Transform, &mut Visibility),
        (Without<Mook>, Without<Bee>, Without<crate::player::Player>),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let heroes: Vec<_> = hero.all().collect();
    let now = time.elapsed_secs();
    for (entity, mut hive, mut tf, mut look) in &mut hives {
        let hive = &mut *hive;
        let mut sway = 0.0;
        let is_loose = hive.rope.as_ref().is_some_and(|rope| {
            let (col, row) = rope.block;
            !grid.is_solid(col, row)
        });
        let is_stepped_on = heroes.iter().any(|(_, feet)| {
            let away = *feet - hive.pos;
            away.x.abs() < 12.0 && (away.y - TILE * 0.5).abs() < 1.0
        });
        if is_loose {
            hive.disturb(&mut commands, &mut fb, &mut grid, SHAKE_TIME);
        } else if is_stepped_on {
            hive.disturb(&mut commands, &mut fb, &mut grid, STEP_SHAKE_TIME);
        }
        match &mut hive.state {
            State::Hangs => {
                hive.drip -= dt;
                if hive.drip <= 0.0 {
                    hive.drip = 1.0 + chance(now + hive.pos.x);
                    let drop = VfxEvent::Dots {
                        color: HONEY,
                        pos: hive.pos - Vec2::new(0.0, 4.0),
                        spread: Vec2::new(6.0, 1.0),
                        force: 0.0,
                        vel: Vec2::NEG_Y,
                        count: 1,
                    };
                    emit_vfx(&mut fb.vfx, drop);
                }
            }
            State::Shakes(left) => {
                *left -= dt;
                if *left > 0.15 {
                    sway = (*left * 60.0).sin();
                }
                if *left <= 0.0 {
                    hive.state = State::Falls(0.0);
                    let cell = (cell_of(hive.pos.x), cell_of(hive.pos.y));
                    grid.caged.remove(&cell);
                }
            }
            State::Falls(speed) => {
                let feet = heroes.iter().map(|&(_, feet)| (MookKind::Regular, feet));
                let mooks = mooks.iter().filter(|(_, mook, ..)| mook.alive);
                let mooks =
                    mooks.map(|(_, _, ex, tf)| (ex.kind, feet_of(tf, ex.kind.frame_dims().2)));
                let bottom = hive.pos - Vec2::new(0.0, TILE * 0.5);
                let falls_on = |(kind, feet): (MookKind, Vec2)| {
                    unit_in_reach(bottom, Vec2::splat(6.0), feet, kind.unit_size())
                };
                let mut bursts = *speed < -40.0 && feet.chain(mooks).any(falls_on);
                *speed = (*speed - FALL_ACCEL * dt).max(-MAX_FALL);
                hive.pos.y += *speed * dt;
                let below = hive.pos.y - TILE * 0.5;
                let (col, row) = (cell_of(hive.pos.x), cell_of(below));
                if *speed < 0.0 && grid.is_solid(col, row) {
                    hive.pos.y = row as f32 * TILE + TILE;
                    if *speed < -BOUNCE_SPEED {
                        *speed *= -0.25;
                        emit_sfx(&mut fb.sfx, Sfx::SlabHit);
                        if let Some(shake) = fb.shake.as_deref_mut() {
                            shake.add(0.2);
                        }
                    } else {
                        bursts = true;
                    }
                }
                if bursts || hive.pos.y < OUT_OF_MAP {
                    hive.burst(&mut commands, &mut fb, &mut grid);
                }
            }
            State::Swarms(swarm) => {
                *look = Visibility::Hidden;
                swarm.life -= dt;
                if swarm.life <= 0.0 {
                    commands.entity(entity).try_despawn();
                    continue;
                }
                let place = |prey: Prey| match prey {
                    Prey::Hero(slot) => {
                        let (_, feet) = heroes.iter().find(|(hero, _)| *hero == slot)?;
                        Some((MookKind::Regular, *feet))
                    }
                    Prey::Mook(mook) => {
                        let (_, mook, ex, tf) = mooks.get(mook).ok()?;
                        let feet = feet_of(tf, ex.kind.frame_dims().2);
                        mook.alive.then_some((ex.kind, feet))
                    }
                };
                swarm.search -= dt;
                if swarm.search <= 0.0 {
                    swarm.search = SEARCH_TIME;
                    let all = mooks.iter().map(|(mook, ..)| Prey::Mook(mook));
                    let all = all.chain(heroes.iter().map(|(slot, _)| Prey::Hero(*slot)));
                    let units = all.filter_map(|prey| Some((prey, place(prey)?)));
                    let cell = (cell_of(hive.pos.x), cell_of(hive.pos.y));
                    let luck = chance(now + hive.pos.y);
                    swarm.seek(&grid, hive.pos, units.collect(), cell, luck);
                }
                let prey = swarm.prey.and_then(place);
                if let Some((_, feet)) = prey {
                    let cell = Vec2::new(cell_of(feet.x) as f32, cell_of(feet.y + 4.0) as f32);
                    swarm.target = cell * TILE + Vec2::new(0.0, 6.0);
                }
                let way = swarm.target - hive.pos;
                if way.length() > 3.0 {
                    hive.pos += way.normalize() * SWARM_SPEED * dt;
                }
                swarm.sting -= dt;
                if swarm.sting <= 0.0 {
                    swarm.sting = 0.4 + 0.3 * chance(now + hive.pos.x);
                    let reach = Vec2::new(16.0, 20.0);
                    let time = swarm.sting + 0.02;
                    emit_panic(&mut fb.panics, hive.pos, reach, Flee::Away, (time, true));
                    swarm.stings += 1;
                    if swarm.stings % 2 == 0 && way.x.abs() < 18.0 {
                        let damage = swarm.stings / 2;
                        let force = Vec2::new(way.normalize_or_zero().x * 25.0, 10.0);
                        match (swarm.prey, prey) {
                            (Some(Prey::Hero(_)), Some((_, feet))) => {
                                strike_hero(&mut enemy_booms, feet, damage);
                            }
                            (Some(Prey::Mook(mook)), Some(_)) => {
                                if let Ok((mook, mut state, mut ex, tf)) = mooks.get_mut(mook) {
                                    let victim = (mook, &mut *state, &mut *ex, tf);
                                    batter_mook(
                                        &mut commands,
                                        &mut fb,
                                        &mut enemy_booms,
                                        sprites.as_deref(),
                                        victim,
                                        damage,
                                        force,
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        (tf.translation.x, tf.translation.y) = (hive.pos.x + sway, hive.pos.y);
    }
}

impl Swarm {
    /// `FindEnemy`.
    fn seek(
        &mut self,
        grid: &TerrainGrid,
        pos: Vec2,
        units: Vec<(Prey, (MookKind, Vec2))>,
        (col, row): (i32, i32),
        luck: f32,
    ) {
        let place = |prey: Prey| {
            units
                .iter()
                .find(|unit| unit.0 == prey)
                .map(|unit| unit.1.1)
        };
        self.found
            .retain(|&prey| place(prey).is_some_and(|feet| (feet.y - pos.y).abs() <= 20.0));
        let last = self.prey.filter(|&prey| place(prey).is_some());
        let near = units.iter().filter(|(prey, (kind, feet))| {
            let reach = Vec2::new(80.0, 24.0);
            !self.found.contains(prey) && unit_in_reach(self.target, reach, *feet, kind.unit_size())
        });
        let far = |feet: Vec2| (feet.x - self.target.x).abs();
        let nearest = near.min_by(|a, b| far(a.1.1).total_cmp(&far(b.1.1)));
        if let Some(&(prey, _)) = nearest {
            self.found.push(prey);
            self.prey = Some(prey);
            return;
        }
        self.prey = last.or(self.found.first().copied());
        if self.prey.is_none() {
            let is_open = |side: i32| grid.raw(col + side, row) == 0;
            if (luck > 0.5 || !is_open(-1)) && is_open(1) {
                self.target.x += TILE;
            } else if is_open(-1) {
                self.target.x -= TILE;
            }
        }
    }
}

/// `RealisticFlySimulatorClass.Update`.
#[allow(clippy::type_complexity)]
pub fn fly_bees(
    mut commands: Commands,
    time: Res<Time>,
    fb: PlayerFeedback,
    hives: Query<&Beehive>,
    mut bees: Query<(
        Entity,
        &mut Bee,
        &mut Transform,
        &mut Sprite,
        &mut Visibility,
    )>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let now = time.elapsed_secs();
    for (i, (entity, mut bee, mut tf, mut sprite, mut look)) in bees.iter_mut().enumerate() {
        let Ok(hive) = hives.get(bee.hive) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        let mut anger = 1.0;
        bee.age += dt;
        if let State::Swarms(swarm) = &hive.state {
            anger = ANGER;
            *look = Visibility::Inherited;
            let is_red = (((now + bee.last) * 10.0) as u32).is_multiple_of(3);
            sprite.color = if is_red {
                Color::srgb(1.0, 0.0, 0.0)
            } else {
                Color::BLACK
            };
            if swarm.life < LAST_TIME {
                bee.last -= dt;
            }
            if bee.last <= 0.0 {
                commands.entity(entity).try_despawn();
                continue;
            }
        }
        let way = hive.pos + bee.home - bee.at;
        let pull = bee.pull * anger;
        bee.vel += way * pull * dt;
        let seed = now * 3.0 + i as f32;
        let zeal = (1.0 + anger) * 0.5;
        if bee.age > 0.1 && chance(seed) < 0.3 {
            let kick = Vec2::new(chance(seed + 0.1), chance(seed + 0.2)) * 32.0 - 16.0;
            bee.vel = bee.vel * (1.0 - 0.2 * zeal) + kick * zeal;
            bee.pull = 1.0 + 24.0 * chance(seed + 0.3);
        }
        let vel = bee.vel * (1.0 - 0.1 * anger * dt);
        bee.vel = vel;
        bee.at += vel * dt;
        let at = bee.at.round();
        (tf.translation.x, tf.translation.y) = (at.x, at.y);
    }
}

/// The sound of a swarm, which fades with it.
#[allow(clippy::type_complexity)]
pub fn buzz(
    mut commands: Commands,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut hives: Query<(Entity, &Beehive, Has<AudioPlayer>, Option<&mut AudioSink>)>,
) {
    let Some(bank) = bank else {
        return;
    };
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    let cam = cameras.iter().next().map(|tf| tf.translation.truncate());
    for (entity, hive, sounds, sink) in &mut hives {
        let State::Swarms(swarm) = &hive.state else {
            continue;
        };
        let falloff = cam.map_or(1.0, |cam| camera_sound_falloff(hive.pos, cam));
        let volume = Volume::Linear(0.25 * swarm.life.min(LAST_TIME) * scale * falloff);
        if let Some(mut sink) = sink {
            sink.set_volume(volume);
        } else if !sounds {
            let clip = bank
                .clip(usize::from(bro_audio::WORLD_BEES[0]))
                .unwrap_or_default();
            let settings = PlaybackSettings::LOOP.with_volume(volume);
            commands
                .entity(entity)
                .insert((AudioPlayer::new(clip), settings));
        }
    }
}
