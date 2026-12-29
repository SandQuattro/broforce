//! The way out of Hell (`HeroLevelExitPortal`, `HellEndPortal`): a storm that sucks
//! the blood in until it is wide enough for the hero.

use std::ops::RangeInclusive;

use bevy::ecs::system::SystemParam;
use bevy::math::Affine2;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
    SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{
    AlphaMode2d, ExtendedMaterial2d, Material2d, Material2dKey, Material2dPipeline,
    Material2dPlugin, MaterialExtension2d,
};

use crate::assets::{bro_audio, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::{MusicState, Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::decor::layer;
use crate::doodads::{
    DoodadSprites, MOOK_GRAVITY, Mook, MookCorpse, MookExtra, feet_of, unit_in_reach,
};
use crate::enter_portal::EnterPortal;
use crate::extraction::ExtractionState;
use crate::flame_worm::{enemy_step, strike_all};
use crate::force_field::{raw_tiles, read_mesh};
use crate::hanging::{Strung, cell_of};
use crate::layers::Z_FRONT;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    EnemyExplosion, Explosion, GunVisual, Player, PlayerBubble, PlayerFeedback, PlayerIntro,
    PlayerLife, SPRITE_OFFSET_Y, raycast_solid_terrain,
};
use crate::spikes::Impaled;
use crate::terrain::TerrainGrid;
use crate::triggers::{HIDDEN_EXPLOSIVES, view_half};
use crate::undead::Rising;
use crate::vehicles::{Engine, is_near};
use crate::vfx::{DistortionWaves, VfxEvent, emit_vfx, next_unit};
use crate::warlock::{Lifted, open_portal};
use crate::weather::{Sky, Weather};

/// `Map.CreateExitPortal`: from the checkpoint.
pub const PLACE: Vec2 = Vec2::new(16.0, 112.0);

/// `bloodLimit` and `bloodIncreaseRate`.
const LIMIT: f32 = 50.0;
const BLOOD_TIME: f32 = 0.35;
/// `windDistance` and `windSpeed`.
const WIND_REACH: f32 = 160.0;
const WIND: f32 = 1560.0;
/// The share of the wind that bends the way of blood.
pub const BLOOD_WIND: f32 = 0.3;
/// The radius of its `SphereCollider`.
pub const ROUND: f32 = 9.0;
/// The same of the open one, and what `TestVanDammeAnim` looks for around the feet.
const DOOR: f32 = 16.0 + 4.0;
const CRUSH_REACH: Vec2 = Vec2::splat(16.0);
const CRUSH_DAMAGE: i32 = 25;
/// `Map.ExplodeUnits`: the closed one keeps the hero out.
const PUSH_REACH: f32 = 24.0;
const PUSH: f32 = 150.0;
/// `portalRate`, and the pause without a hero near the place of the portals.
const SUMMON_TIME: f32 = 2.0;
const SUMMON_RETRY: f32 = 0.05;
const SUMMON_NEAR: Vec2 = Vec2::new(128.0, 80.0);
const SUMMON_ROW: i32 = -6;
const SUMMON_RANGE: i32 = 8;
const SINK_SPEED: f32 = 32.0;
const LOWEST: f32 = 128.0;
/// How high over the ground the closed one and the open one hang.
const HEIGHTS: [f32; 2] = [120.0, 136.0];
const SPARK_TIME: f32 = 0.1;
/// `redFlashTimer`.
const RED_TIME: f32 = 0.2;
/// `portalVisualsDelay`.
const GROWS_AT: f32 = 0.4;

#[derive(Component, Default)]
#[require(Transform, Visibility, Engine = rumble(0.0, 250.0, 500.0))]
pub struct ExitPortal {
    age: f32,
    blood: f32,
    /// Time since the last drop that the sight of it brought.
    seen: f32,
    summons: f32,
    /// Time since it opened.
    open: Option<f32>,
    /// A shot has struck the full one.
    is_struck: bool,
    /// Blood that has touched it in this frame.
    stains: u32,
    /// The part of the limit at the last stain (`growingProgress`).
    core: f32,
    red: f32,
    spark: f32,
}

impl ExitPortal {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    fn look(&self) -> Look {
        Look {
            clip: self.open.map_or(Clip::Grows(self.age), Clip::Appears),
            age: self.age,
            white: 1.0,
        }
    }

    #[cfg(test)]
    pub fn blood(&self) -> f32 {
        self.blood
    }

    /// `CreateDecal`.
    pub fn stain(&mut self) {
        self.stains += 1;
    }

    /// `WindController.AddWindSuction` with the wind of `CreateWind`,
    /// `CreateStrongerWind`, and `OpenPortal`. `None` outside of its cells.
    pub fn wind(&self, grid: &TerrainGrid, portal: Vec2, at: Vec2) -> Option<Vec2> {
        let strength = if self.is_open() {
            1.3
        } else if self.blood > LIMIT {
            0.66
        } else {
            0.4
        };
        let [cell, middle] = [at, portal].map(|p| IVec2::new(cell_of(p.x), cell_of(p.y)));
        let reach = (WIND_REACH / TILE).ceil() as i32;
        let away = cell - middle;
        let blows = |d: i32| (-reach..reach).contains(&d);
        if !blows(away.x) || !blows(away.y) || grid.is_solid(cell.x, cell.y) {
            return None;
        }
        let way = portal - cell.as_vec2() * TILE;
        let far = way.length();
        let share = 1.0 - ((far - TILE) / WIND_REACH).clamp(0.0, 1.0);
        Some(way / far.max(1.0) * share * WIND * strength)
    }
}

/// The wind at the feet of a unit.
fn wind_at(
    portals: &Query<(&ExitPortal, &Transform)>,
    grid: &TerrainGrid,
    feet: Vec2,
) -> Option<Vec2> {
    let at = feet + Vec2::new(0.0, TILE * 0.5);
    let blows =
        |(portal, tf): (&ExitPortal, &Transform)| portal.wind(grid, tf.translation.truncate(), at);
    portals.iter().find_map(blows)
}

/// `TestVanDammeAnim.CalculateMovement`.
#[allow(clippy::type_complexity)]
pub fn blow_to_exit_portal(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    portals: Query<(&ExitPortal, &Transform)>,
    mut heroes: Query<(&mut Player, &Transform)>,
    mut mooks: Query<
        (&mut Mook, &mut MookExtra, &Transform),
        (Without<Strung>, Without<Rising>, Without<Lifted>),
    >,
    mut corpses: Query<(&mut MookCorpse, &Transform), (Without<Strung>, Without<Impaled>)>,
) {
    let Some(dt) = enemy_step(&fb, &time).filter(|_| !portals.is_empty()) else {
        return;
    };
    for (mut hero, tf) in &mut heroes {
        let Some(wind) = wind_at(&portals, &grid, feet_of(tf, SPRITE_OFFSET_Y)) else {
            continue;
        };
        if let Some(buffs) = fb.buffs.as_deref_mut() {
            buffs.blast_x += wind.x * dt;
        }
        // The ground holds him as long as he weighs more.
        if !hero.on_ladder && (!hero.grounded || wind.y > MOOK_GRAVITY) {
            hero.vel.y += wind.y * dt;
        }
    }
    for (mut mook, mut ex, tf) in &mut mooks {
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        if let Some(wind) = wind_at(&portals, &grid, feet) {
            ex.blast_x += wind.x * dt;
            mook.vel.y += wind.y * dt;
        }
    }
    for (mut corpse, tf) in &mut corpses {
        if let Some(wind) = wind_at(&portals, &grid, corpse.feet(tf)) {
            corpse.vel += wind * dt;
            corpse.grounded &= wind.y <= MOOK_GRAVITY;
        }
    }
}

/// `HeroLevelExitPortal.Damage`: the closed one is ground for the shots. Runs before
/// `update_bullets`.
pub fn strike_exit_portal(mut blows: Blows, mut portals: Query<(&mut ExitPortal, &Transform)>) {
    let mut closed: Vec<_> = portals.iter_mut().filter(|(p, _)| !p.is_open()).collect();
    let shell = |tf: &Transform| Shell {
        center: tf.translation.truncate(),
        half: Vec2::ZERO,
        round: ROUND,
    };
    let shells: Vec<Shell> = closed.iter().map(|(_, tf)| shell(tf)).collect();
    if shells.is_empty() {
        return;
    }
    for (i, _) in blows.at(&shells) {
        closed[i].0.is_struck = true;
    }
}

/// What a portal changes in the level around it.
#[derive(SystemParam)]
pub struct Surroundings<'w> {
    weather: Option<ResMut<'w, Weather>>,
    waves: Option<ResMut<'w, DistortionWaves>>,
    music: Option<ResMut<'w, MusicState>>,
}

/// `HeroLevelExitPortal.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_exit_portal(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut around: Surroundings,
    sprites: Option<Res<DoodadSprites>>,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<ExitPortal>)>,
    mut heroes: Query<(
        &mut Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut corpses: Query<(&mut MookCorpse, &Transform)>,
    mut portals: Query<
        (&mut ExitPortal, &mut Transform),
        (Without<Player>, Without<Mook>, Without<MookCorpse>),
    >,
    mut rng: Local<u32>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (mut portal, mut tf) in &mut portals {
        let portal = &mut *portal;
        let at = tf.translation.truncate();
        if portal.age == 0.0 {
            if let Some(weather) = around.weather.as_deref_mut() {
                weather.switch(Sky::Night);
            }
            emit_sfx(&mut fb.sfx, Sfx::ExitPortalSpawn);
        }
        let was_grown = portal.age >= GROWS_AT;
        portal.age += dt;
        portal.spark -= dt;
        portal.red -= dt;

        strike_all(
            &mut commands,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            &mut mooks,
            None,
            (CRUSH_DAMAGE, Vec2::ZERO),
            |kind, feet| unit_in_reach(at, CRUSH_REACH, feet, kind.unit_size()),
        );
        for (mut corpse, tf) in &mut corpses {
            if unit_in_reach(at, CRUSH_REACH, corpse.feet(tf), corpse.kind.unit_size()) {
                corpse.hurt(CRUSH_DAMAGE);
            }
        }

        let height = HEIGHTS[usize::from(portal.is_open())];
        if floor_below(&grid, at).is_some_and(|floor| floor + height < at.y) && at.y > LOWEST {
            tf.translation.y -= SINK_SPEED * dt;
        }
        if let Some(open) = &mut portal.open {
            *open += dt;
            continue;
        }
        if !was_grown && portal.age >= GROWS_AT {
            ring(&mut around, at);
        }

        if cameras.iter().any(|v| is_near(v, at, Vec2::splat(-32.0))) {
            portal.seen += dt;
            if portal.seen >= BLOOD_TIME {
                portal.seen -= BLOOD_TIME;
                portal.blood += 1.0;
            }
        }
        if portal.stains > 0 {
            portal.blood += portal.stains as f32;
            portal.core = portal.blood / LIMIT;
            portal.red = RED_TIME;
        }
        let is_full = portal.blood >= LIMIT;
        if is_full && (portal.is_struck || portal.stains > 0) {
            // `OpenPortal`.
            portal.open = Some(0.0);
            ring(&mut around, at);
            if let Some(music) = around.music.as_deref_mut() {
                music.fade_out();
            }
            emit_sfx(&mut fb.sfx, Sfx::ExitPortalOpen);
            continue;
        }
        if portal.stains > 0 && portal.spark <= 0.0 {
            portal.spark = SPARK_TIME + 0.05 * next_unit(&mut rng);
            emit_sfx(&mut fb.sfx, Sfx::ExitPortalZap);
        }
        (portal.is_struck, portal.stains) = (false, 0);

        let hero = heroes.single_mut().ok().filter(|(.., intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.is_some_and(|life| life.dead)
        });
        let Some((mut hero, hero_tf, ..)) = hero else {
            continue;
        };
        let feet = feet_of(hero_tf, SPRITE_OFFSET_Y);
        let way = feet + Vec2::new(0.0, 8.0) - at;
        if way.length() < PUSH_REACH {
            let force = way / way.length().max(PUSH_REACH) * PUSH;
            if let Some(buffs) = fb.buffs.as_deref_mut() {
                buffs.blast_x = (buffs.blast_x + force.x * 0.5).clamp(-200.0, 200.0);
            }
            hero.vel.y = (hero.vel.y + force.y).min(300.0);
        }
        portal.summons += dt;
        if portal.summons >= SUMMON_TIME {
            let away = (feet - at - Vec2::new(0.0, SUMMON_ROW as f32 * 8.0)).abs();
            if !away.cmple(SUMMON_NEAR).all() {
                portal.summons -= SUMMON_RETRY;
                continue;
            }
            portal.summons -= SUMMON_TIME;
            let mut places = summon_places(&grid, at);
            for _ in 0..2 {
                if !places.is_empty() {
                    let pick = (next_unit(&mut rng) * places.len() as f32) as usize;
                    let place = places.swap_remove(pick.min(places.len() - 1));
                    open_portal(&mut commands, sprites.as_deref(), place, None);
                }
            }
        }
    }
}

fn ring(around: &mut Surroundings, at: Vec2) {
    if let Some(waves) = around.waves.as_deref_mut() {
        waves.spawn_large_ring(at);
    }
}

/// `CalculateDesiredHeight`: the highest ground under five columns.
fn floor_below(grid: &TerrainGrid, at: Vec2) -> Option<f32> {
    let (col, row) = (cell_of(at.x), cell_of(at.y));
    let columns: RangeInclusive<i32> = col - 2..=col + 2;
    let top = columns.filter_map(|col| (0..=row).rev().find(|&row| grid.is_solid(col, row)));
    top.max().map(|row| (row as f32 + 0.5) * TILE)
}

/// `WarlockPortalController.SpawnPortals`: the floors around that have three free
/// cells above them and a free line to the middle.
fn summon_places(grid: &TerrainGrid, portal: Vec2) -> Vec<Vec2> {
    let place = |col: i32, row: i32| IVec2::new(col, row).as_vec2() * TILE;
    let (col, row) = (cell_of(portal.x), cell_of(portal.y) + SUMMON_ROW);
    let middle = place(col, row) + Vec2::new(0.0, 4.0);
    let around = |v: i32| v - SUMMON_RANGE..=v + SUMMON_RANGE;
    let cells = around(col).flat_map(|i| around(row).map(move |j| (i, j)));
    let suits = |&(i, j): &(i32, i32)| {
        let way = middle - place(i, j + 4);
        grid.is_solid(i, j)
            && (1..4).all(|up| !grid.is_solid(i, j + up))
            && raycast_solid_terrain(grid, place(i, j + 4), way.normalize_or_zero(), way.length())
                .is_none()
    };
    cells.filter(suits).map(|(i, j)| place(i, j + 1)).collect()
}

/// `SpinAndScaleDown`: the hero in the portal.
#[derive(Component)]
pub struct Sucked {
    feet: Vec2,
    turn: f32,
    scale: f32,
    /// `distanceFromCenter`.
    far: f32,
    delay: f32,
}

impl Sucked {
    fn step(&mut self, portal: Vec2, dt: f32) {
        let turn = |angle: f32| Vec2::from_angle(angle);
        let round = 40.0_f32.to_radians() * dt;
        self.feet = portal + turn(round).rotate(self.feet - portal);
        self.turn += round;
        let middle = self.feet + turn(self.turn).rotate(Vec2::new(0.0, 8.0));
        let spin = -720.0_f32.to_radians() * dt;
        self.feet = middle + turn(spin).rotate(self.feet - middle);
        self.turn += spin;
        if self.delay >= 0.0 {
            self.delay -= dt;
            return;
        }
        self.scale = (self.scale - 0.3 * dt).max(0.0);
        let way = (self.feet - portal).normalize_or_zero();
        self.feet = portal + way * self.scale * self.far;
    }

    fn place(&self, tf: &mut Transform) {
        let up = Vec2::from_angle(self.turn).rotate(Vec2::new(0.0, SPRITE_OFFSET_Y * self.scale));
        tf.translation = (self.feet + up).extend(tf.translation.z);
        tf.rotation = Quat::from_rotation_z(self.turn);
        tf.scale = Vec3::new(self.scale, self.scale, 1.0);
    }
}

/// `TestVanDammeAnim.SuckIntoPortal`.
#[allow(clippy::type_complexity)]
pub fn enter_exit_portal(
    mut commands: Commands,
    time: Res<Time>,
    mut end: ResMut<ExtractionState>,
    portals: Query<(&ExitPortal, &Transform), Without<Player>>,
    mut heroes: Query<
        (
            Entity,
            &mut Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
            Option<&mut Sucked>,
        ),
        With<Player>,
    >,
    mut guns: Query<&mut Visibility, With<GunVisual>>,
    mut bubbles: Query<&mut PlayerBubble>,
) {
    let Some((_, portal)) = portals.iter().find(|(portal, _)| portal.is_open()) else {
        return;
    };
    let portal = portal.translation.truncate();
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (hero, mut tf, intro, life, sucked) in &mut heroes {
        if let Some(mut sucked) = sucked {
            sucked.step(portal, dt);
            sucked.place(&mut tf);
            for mut gun in &mut guns {
                *gun = Visibility::Hidden;
            }
            continue;
        }
        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let far = feet.distance(portal);
        let is_away = intro.is_some_and(|i| i.pending) || life.is_some_and(|life| life.dead);
        if far <= DOOR && !is_away && !end.is_over() {
            end.leave_through_portal();
            bubbles.iter_mut().for_each(|mut bubble| bubble.leave());
            commands.entity(hero).insert(Sucked {
                feet,
                turn: 0.0,
                scale: 1.0,
                far,
                delay: 0.25,
            });
        }
    }
}

/// `Map.DoLevelEndExplosions` with its `HiddenExplosives`.
#[allow(clippy::too_many_arguments)]
pub fn blow_up_hell(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    end: Res<ExtractionState>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut booms: MessageWriter<Explosion>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut wait: Local<f32>,
    mut rng: Local<u32>,
) {
    let Some(view) = cameras.iter().next().filter(|_| end.is_in_portal()) else {
        return;
    };
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = 0.1 + 0.3 * next_unit(&mut rng);
    let mut any = || {
        let share = Vec2::new(next_unit(&mut rng), next_unit(&mut rng)) * 2.8 - 1.4;
        view.translation.truncate() + share * view_half(view)
    };
    let burns = |at: &Vec2| {
        let (col, row) = (cell_of(at.x), cell_of(at.y));
        let is_inside = grid.cells.get(row as usize).is_some_and(|cells| {
            // A negative number becomes a great one.
            (col as usize) < cells.len()
        });
        is_inside
            && (grid.is_solid(col, row)
                || grid.is_solid(col, row - 2)
                || grid.is_ladder(col, row)
                || grid.back_raw(col, row) != 0)
    };
    if let Some(pos) = (0..50).map(|_| any()).find(burns) {
        booms.write(Explosion {
            pos,
            radius: 58.0,
            damage: 20,
            units: HIDDEN_EXPLOSIVES,
            ..default()
        });
        let plumes = VfxEvent::Plumes {
            pos,
            count: 3 + (next_unit(&mut rng) * 2.0) as u8,
            speed: 450.0,
        };
        emit_vfx(&mut vfx, plumes);
    }
}

/// The voice of a portal (`AudioSource`): its volume, and the distances at which it
/// begins to fade and is silent.
pub fn rumble(volume: f32, near: f32, far: f32) -> Engine {
    Engine {
        clip: bro_audio::WORLD_EXIT_PORTAL_LOOP[0],
        volume,
        pitch: 1.0,
        near,
        far,
        runs: true,
    }
}

/// Behind the units (`HellLevelPortal`).
pub const DEPTH: f32 = layer(6.4);
/// Over the units, in the light of its own.
pub const GLOW: f32 = Z_FRONT + 0.01 - DEPTH;
const DISC_FRAMES: usize = 4;
const DISC_FRAME: f32 = 0.0334;
const ZAP_CELL: f32 = 128.0;
const ZAP_SIZE: f32 = 60.0;
const ZAP_LIFE: f32 = 0.3;
const FLASH_LIFE: f32 = 0.25;

/// What `HellEndPortal` plays, and for how long: `portalGrowingAppear` after the big one
/// has gone, `portalAppear` with `portalAmbient`, or `portalDisappear`.
#[derive(Clone, Copy)]
pub enum Clip {
    Grows(f32),
    Appears(f32),
    Disappears(f32),
}

/// `HellEndPortal`.
pub struct Look {
    pub clip: Clip,
    pub age: f32,
    /// `whiteLevel`: a thread of the swirl that is so bright has its full colour.
    pub white: f32,
}

/// The pictures of a portal, from the back to the front.
#[derive(Component, Clone, Copy, PartialEq)]
#[require(Visibility)]
pub enum Part {
    Ring,
    Disc,
    Dot,
    Core,
    Star,
    Tendrils,
    Flash,
}

/// A particle of `buildup`.
#[derive(Component)]
pub struct Zap(f32);

/// A value between the keys of a clip.
fn keyed(keys: &[(f32, f32)], time: f32) -> f32 {
    let next = keys.iter().position(|key| key.0 > time);
    match next {
        Some(0) => keys[0].1,
        Some(i) => {
            let ((t0, a), (t1, b)) = (keys[i - 1], keys[i]);
            a + (b - a) * (time - t0) / (t1 - t0)
        }
        None => keys[keys.len() - 1].1,
    }
}

/// The same between keys with a slope, as `AnimationCurve` does it.
pub fn curved(keys: &[(f32, f32, f32)], time: f32) -> f32 {
    let Some(pair) = keys.windows(2).find(|pair| time < pair[1].0) else {
        return keys[keys.len() - 1].1;
    };
    let ((t0, a, up), (t1, b, down)) = (pair[0], pair[1]);
    let span = t1 - t0;
    let s = (time - t0) / span;
    let r = 1.0 - s;
    let ends = a * r * r * (1.0 + 2.0 * s) + b * s * s * (3.0 - 2.0 * s);
    ends + span * s * r * (up * r - down * s)
}

/// `whiteFlash`: its size and colour.
fn flash(time: f32) -> Option<(f32, Color)> {
    let share = time / FLASH_LIFE;
    let green = [(0.282, 1.0), (0.532, 0.518), (0.735, 0.212), (1.0, 0.047)];
    let (green, blue) = (
        keyed(&green, share),
        keyed(&[(0.282, 1.0), (0.532, 0.0)], share),
    );
    (share < 1.0).then(|| (1.0 - share * share, Color::srgb(1.0, green, blue)))
}

impl Part {
    /// Its scale at a time of the clip.
    fn scale(self, clip: Clip) -> f32 {
        const PULSE: [(f32, f32); 7] = [
            (0.0, 1.0),
            (0.5, 0.978),
            (1.0, 1.003),
            (1.567, 0.997),
            (2.0, 1.001),
            (2.35, 0.998),
            (3.0, 1.0),
        ];
        const RING: [(f32, f32); 4] = [(0.0, 0.0), (0.15, 1.0), (0.25, 0.86), (0.5, 0.0)];
        /// `ping`, a particle that lives for half a second from 0.5 s on.
        const STAR: [(f32, f32, f32); 3] = [(0.0, 0.0, 12.841), (0.156, 1.0, 0.0), (1.0, 0.0, 0.0)];
        let grown = |time: f32, whole: f32| (time / whole).clamp(0.0, 1.0);
        let shrunk = |time: f32| (1.0 - time / 0.333).max(0.0);
        match clip {
            Clip::Grows(age) => {
                let since = age - GROWS_AT;
                match self {
                    Self::Disc => shrunk(age),
                    Self::Tendrils if since < 0.0 => 45.0 * shrunk(age),
                    Self::Tendrils => 20.0 * grown(since, 0.75),
                    Self::Dot => grown(since, 0.233),
                    Self::Flash => flash(age).map_or(0.0, |(scale, _)| scale),
                    Self::Ring | Self::Core | Self::Star => 0.0,
                }
            }
            Clip::Appears(time) => {
                let pulse = keyed(&PULSE, (time - 2.0).max(0.0) % 3.0);
                match self {
                    Self::Ring => keyed(&RING, time),
                    Self::Disc => grown(time, 0.417) * pulse,
                    Self::Tendrils => 45.0 * grown(time, 0.5) * pulse,
                    Self::Flash => flash(time).map_or(0.0, |(scale, _)| scale),
                    Self::Dot | Self::Core | Self::Star => 0.0,
                }
            }
            Clip::Disappears(time) => match self {
                Self::Disc => shrunk(time),
                Self::Tendrils => 45.0 * shrunk(time),
                Self::Star => curved(&STAR, (time - 0.5).max(0.0) / 0.5),
                _ => 0.0,
            },
        }
    }
}

/// Gives a new portal its pictures.
#[allow(clippy::type_complexity)]
pub fn dress_portals(
    mut commands: Commands,
    art: Option<Res<PortalArt>>,
    portals: Query<Entity, Or<(Added<ExitPortal>, Added<EnterPortal>)>>,
) {
    let Some(art) = art else {
        return;
    };
    for portal in &portals {
        commands.entity(portal).with_children(|parts| {
            let hidden = |depth: f32| Transform::from_xyz(0.0, 0.0, depth).with_scale(Vec3::ZERO);
            let shapes = [
                (Part::Ring, &art.ring),
                (Part::Disc, &art.disc),
                (Part::Dot, &art.dot),
                (Part::Core, &art.core),
            ];
            for (i, (part, (mesh, material))) in shapes.into_iter().enumerate() {
                let look = (Mesh2d(mesh.clone()), MeshMaterial2d(material.clone()));
                parts.spawn((part, look, hidden(0.01 * i as f32)));
            }
            let (mesh, material) = &art.tendrils;
            let look = (Mesh2d(mesh.clone()), MeshMaterial2d(material.clone()));
            parts.spawn((Part::Tendrils, look, hidden(GLOW)));
            let sprite = |image: &Handle<Image>, size: f32| Sprite {
                image: image.clone(),
                custom_size: Some(Vec2::splat(size)),
                ..default()
            };
            parts.spawn((Part::Star, sprite(&art.star, 30.0), hidden(0.05)));
            parts.spawn((Part::Flash, sprite(&art.flash, 80.0), hidden(GLOW + 0.02)));
        });
    }
}

/// `HellEndPortal.Update` and its clips.
#[allow(clippy::type_complexity)]
pub fn draw_portals(
    art: Option<Res<PortalArt>>,
    tendrils: Option<ResMut<Assets<TendrilsMaterial>>>,
    shapes: Option<ResMut<Assets<SelfLitMaterial>>>,
    portals: Query<(Option<&ExitPortal>, Option<&EnterPortal>, &Children)>,
    mut parts: Query<(&Part, &mut Transform, Option<&mut Sprite>)>,
) {
    let (Some(art), Some(mut tendrils), Some(mut shapes)) = (art, tendrils, shapes) else {
        return;
    };
    for (exit, enter, children) in &portals {
        let look = exit.map(ExitPortal::look);
        let Some(Look { clip, age, white }) = look.or_else(|| enter.map(EnterPortal::look)) else {
            continue;
        };
        if let Some(mut material) = tendrils.get_mut(&art.tendrils.1) {
            material.state = Vec4::new(age, white, 0.0, 0.0);
        }
        if let Some(mut disc) = shapes.get_mut(&art.disc.1) {
            let frame = (age / DISC_FRAME) as usize % DISC_FRAMES;
            disc.base.uv_transform.translation.x = frame as f32 / DISC_FRAMES as f32;
        }
        for &child in children {
            let Ok((&part, mut tf, sprite)) = parts.get_mut(child) else {
                continue;
            };
            // `draw_exit_portal` draws the core.
            if part != Part::Core {
                let scale = part.scale(clip);
                tf.scale = Vec3::new(scale, scale, 1.0);
            }
            if part == Part::Flash
                && let Some(mut sprite) = sprite
                && let Clip::Grows(time) | Clip::Appears(time) = clip
            {
                sprite.color = flash(time).map_or(Color::NONE, |(_, color)| color);
            }
        }
    }
}

/// The small portal that grows, and the voice of the exit portal.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn draw_exit_portal(
    mut commands: Commands,
    time: Res<Time>,
    fb: PlayerFeedback,
    art: Option<Res<PortalArt>>,
    mut portals: Query<(Entity, &ExitPortal, &mut Engine, &Children)>,
    mut parts: Query<(&Part, &mut Transform, &mut Visibility)>,
    mut zaps: Query<(Entity, &mut Zap, &mut Sprite)>,
    mut rng: Local<u32>,
) {
    let Some(art) = art else {
        return;
    };
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut zap, mut sprite) in &mut zaps {
        zap.0 += dt;
        if zap.0 >= ZAP_LIFE {
            commands.entity(entity).try_despawn();
        }
        sprite.rect = Some(zap_rect(zap.0));
    }
    for (entity, portal, mut engine, children) in &mut portals {
        // `Mathf.Lerp` with the time since the last frame.
        let (volume, speed) = if portal.is_open() {
            engine.pitch += (1.3 - engine.pitch) * (3.0 * dt).min(1.0);
            (1.2, 25.0)
        } else {
            (0.5 + 0.2 * (portal.blood / LIMIT).min(1.0), 13.0)
        };
        engine.volume += (volume - engine.volume) * (speed * dt).min(1.0);
        for &child in children {
            let Ok((Part::Core, mut tf, mut sight)) = parts.get_mut(child) else {
                continue;
            };
            let scale = match portal.is_open() {
                true => 0.0,
                false => tf.scale.x + (portal.core - tf.scale.x) * (4.0 * dt).min(1.0),
            };
            tf.scale = Vec3::new(scale, scale, 1.0);
            *sight = match portal.red > 0.0 {
                true => Visibility::Inherited,
                false => Visibility::Hidden,
            };
        }
        if portal.red == RED_TIME {
            let turn = (next_unit(&mut rng) * 2.0 - 1.0) * std::f32::consts::PI;
            let sprite = Sprite {
                image: art.zap.clone(),
                rect: Some(zap_rect(0.0)),
                custom_size: Some(Vec2::splat(ZAP_SIZE)),
                ..default()
            };
            let tf = Transform::from_xyz(0.0, 0.0, GLOW + 0.01)
                .with_rotation(Quat::from_rotation_z(turn));
            commands.entity(entity).with_child((Zap(0.0), sprite, tf));
        }
    }
}

fn zap_rect(time: f32) -> Rect {
    let left = (time / ZAP_LIFE * 8.0).floor().min(7.0) * ZAP_CELL;
    Rect::new(left, 0.0, left + ZAP_CELL, ZAP_CELL)
}

/// The weather does not colour it, but it does colour the units before it.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct SelfLit {}

pub type SelfLitMaterial = ExtendedMaterial2d<ColorMaterial, SelfLit>;

impl MaterialExtension2d for SelfLit {
    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let targets = descriptor.fragment.iter_mut().flat_map(|f| &mut f.targets);
        for target in targets.flatten() {
            target.blend = Some(BlendState {
                // `Grade` colours what the alpha of the picture covers.
                alpha: BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::OneMinusSrcAlpha,
                    operation: BlendOperation::Add,
                },
                ..BlendState::ALPHA_BLENDING
            });
        }
        Ok(())
    }
}

/// `Custom/ScrollingTendrils2`.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct TendrilsMaterial {
    /// The seconds and `_White`.
    #[uniform(0)]
    pub state: Vec4,
    #[texture(1)]
    #[sampler(4)]
    tendrils: Handle<Image>,
    #[texture(2)]
    bumps: Handle<Image>,
    #[texture(3)]
    mask: Handle<Image>,
}

impl Material2d for TendrilsMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/tendrils.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Resource, Default)]
pub struct PortalArt {
    ring: Shape,
    disc: Shape,
    dot: Shape,
    core: Shape,
    tendrils: (Handle<Mesh>, Handle<TendrilsMaterial>),
    flash: Handle<Image>,
    zap: Handle<Image>,
    star: Handle<Image>,
    pub crumb: Handle<Image>,
}

type Shape = (Handle<Mesh>, Handle<SelfLitMaterial>);

fn load_portal(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TendrilsMaterial>>,
    mut shapes: ResMut<Assets<SelfLitMaterial>>,
) {
    let root = local_assets_dir().join("biomes/portal");
    let load = |name: &str| {
        let (w, h, pixels) = read_rgba_file(&root.join(format!("{name}.rgba")))?;
        Ok::<_, String>(rgba_to_image(w, h, pixels, false))
    };
    let mut read = || -> Result<PortalArt, String> {
        let bytes = std::fs::read(root.join("exit_tendrils.mesh")).map_err(|e| e.to_string())?;
        let mesh = read_mesh(&bytes).ok_or("exit_tendrils.mesh is broken")?;
        let material = TendrilsMaterial {
            state: Vec4::ZERO,
            tendrils: images.add(raw_tiles(load("exit_tendrils")?)),
            bumps: images.add(raw_tiles(load("exit_bumps")?)),
            mask: images.add(raw_tiles(load("exit_mask")?)),
        };
        let parts = ["ring", "disc", "dot", "flash", "zap"];
        let [ring, disc, dot, flash, zap] = parts.map(|part| load(&format!("exit_{part}")));
        let (ring, disc, dot) = (images.add(ring?), images.add(disc?), images.add(dot?));
        let tendrils = (meshes.add(mesh), materials.add(material));
        let mut shape = |image: &Handle<Image>, size: f32, color: Color, frames: usize| {
            let base = ColorMaterial {
                color,
                uv_transform: Affine2::from_scale(Vec2::new(1.0 / frames as f32, 1.0)),
                ..image.clone().into()
            };
            let material = SelfLitMaterial {
                base,
                extension: SelfLit {},
            };
            (
                meshes.add(Rectangle::from_length(size)),
                shapes.add(material),
            )
        };
        Ok(PortalArt {
            ring: shape(&ring, 88.0, Color::WHITE, 1),
            disc: shape(&disc, 135.0, Color::WHITE, DISC_FRAMES),
            dot: shape(&dot, 20.0, Color::WHITE, 1),
            core: shape(&ring, 20.0, Color::srgb(1.0, 0.0, 0.0), 1),
            tendrils,
            flash: images.add(flash?),
            zap: images.add(zap?),
            star: images.add(load("enter_star")?),
            crumb: images.add(load("enter_crumb")?),
        })
    };
    match read() {
        Ok(art) => commands.insert_resource(art),
        Err(err) => error!(%err, "the portals of Hell cannot be drawn"),
    }
}

pub struct PortalPlugin;

impl Plugin for PortalPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            Material2dPlugin::<TendrilsMaterial>::default(),
            Material2dPlugin::<SelfLitMaterial>::default(),
        ))
        .add_systems(Startup, load_portal);
    }
}

pub fn spawn_exit_portal(commands: &mut Commands, checkpoint: Vec2) {
    let at = (checkpoint + PLACE).extend(DEPTH);
    commands.spawn((ExitPortal::default(), Transform::from_translation(at)));
}
