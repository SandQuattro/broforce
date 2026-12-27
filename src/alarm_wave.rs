//! `AlarmWaveExplosion`: the howl of an `Alarm Tower` that runs through the level.

use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_2, PI};

use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
    SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{
    AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin,
};

use crate::alarms::Alert;
use crate::assets::{local_assets_dir, read_rgba_file, rgba_to_image};
use crate::decor::{Cell, center};
use crate::doors::door_on_way;
use crate::flame_worm::enemy_step;
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::terrain::TerrainGrid;
use crate::vfx::{Z_VFX, next_unit};

/// `AlarmWaveExplosion`, a `FlashBangExplosion`: the howl of the siren floods the
/// cells around it.
#[derive(Component)]
pub struct AlarmWave {
    pub at: Vec2,
    points: Vec<Point>,
    used: HashSet<Cell>,
    clock: f32,
    age: f32,
}

/// `FlashBangPoint`: a cell, and the way into it.
#[derive(Clone, Copy)]
struct Point {
    cell: Cell,
    way: Cell,
}

impl AlarmWave {
    /// `totalExplosions` and `explosionRate`.
    const CELLS: usize = 52;
    const STEP: f32 = 0.16;
    /// `randomExtraGrow`.
    const LEAPS: f32 = 0.2;

    pub fn from(cell: Cell) -> Self {
        Self {
            at: center(cell),
            points: vec![Point { cell, way: (0, 0) }],
            used: HashSet::new(),
            clock: Self::STEP,
            age: 0.0,
        }
    }

    /// `RunPoints`: the cells that it takes now.
    fn spread(&mut self, grid: &TerrainGrid, roll: &mut impl FnMut() -> f32) -> &[Point] {
        let is_inside = |(col, row): Cell| {
            (0..grid.width as i32).contains(&col) && (0..grid.height as i32).contains(&row)
        };
        let is_free = |cell: Cell| is_inside(cell) && !grid.is_solid(cell.0, cell.1);
        let has_door = |cell: Cell| {
            let middle = center(cell);
            let reach = Vec2::X * 7.0;
            door_on_way(grid, middle - reach, middle + reach).is_some()
        };
        let mut taken = vec![];
        for Point { cell, way } in std::mem::take(&mut self.points) {
            let ways = [
                ((-1, 0), way.0 <= 0),
                ((1, 0), way.0 >= 0),
                ((0, -1), way.1 <= 0),
                ((0, 1), way.1 >= 0),
            ];
            for (side, _) in ways.into_iter().filter(|(_, may)| *may) {
                let next = |by: i32| (cell.0 + side.0 * by, cell.1 + side.1 * by);
                if has_door(next(1)) || !is_free(next(1)) || !self.used.insert(next(1)) {
                    continue;
                }
                taken.push(Point {
                    cell: next(1),
                    way: side,
                });
                if roll() < Self::LEAPS && is_free(next(2)) && self.used.insert(next(2)) {
                    taken.push(Point {
                        cell: next(2),
                        way: side,
                    });
                }
            }
        }
        self.points = taken;
        &self.points
    }
}

/// `ExplosionPuffRedAlarmWave`.
#[derive(Component)]
pub struct Ripple(f32);

impl Ripple {
    const SIZE: Vec2 = Vec2::new(16.0, 64.0);
    const FRAME: f32 = 0.011;
    const FRAMES: usize = 32;
    /// `pauseFrame` and `pauseTime`.
    const RESTS_AT: f32 = 12.0;
    const REST: f32 = 0.33;

    fn frame(&self) -> usize {
        let rested = (self.0 - Self::RESTS_AT * Self::FRAME).clamp(0.0, Self::REST);
        ((self.0 - rested) / Self::FRAME) as usize
    }
}

/// `Particles/Additive (Soft)`: the red of a ripple brightens what is behind it.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct RippleMaterial {
    /// The left edge and the width of the cell on the sheet.
    #[uniform(0)]
    cell: Vec4,
    #[texture(1)]
    #[sampler(2)]
    sheet: Handle<Image>,
}

impl Material2d for RippleMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/soft_additive.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let targets = descriptor.fragment.iter_mut().flat_map(|f| &mut f.targets);
        for target in targets.flatten() {
            target.blend = Some(BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::One,
                    dst_factor: BlendFactor::OneMinusSrc,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent::OVER,
            });
        }
        Ok(())
    }
}

/// The looks of a [`Ripple`], one for each frame.
#[derive(Resource, Default)]
pub struct RippleArt {
    mesh: Handle<Mesh>,
    frames: Vec<Handle<RippleMaterial>>,
}

impl RippleArt {
    fn look(&self, frame: usize) -> Handle<RippleMaterial> {
        self.frames.get(frame).cloned().unwrap_or_default()
    }
}

fn load_ripple(
    mut art: ResMut<RippleArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<RippleMaterial>>,
) {
    let path = local_assets_dir().join("biomes/interactive/alarm_pulse.rgba");
    let sheet = match read_rgba_file(&path) {
        Ok((w, h, pixels)) => images.add(rgba_to_image(w, h, pixels, false)),
        Err(err) => {
            error!(%err, "the howl of the sirens cannot be drawn");
            return;
        }
    };
    let width = 1.0 / Ripple::FRAMES as f32;
    let frame = |frame: usize| RippleMaterial {
        cell: Vec4::new(frame as f32 * width, width, 0.0, 0.0),
        sheet: sheet.clone(),
    };
    art.mesh = meshes.add(Rectangle::from_size(Ripple::SIZE));
    let frames = (0..Ripple::FRAMES).map(|i| materials.add(frame(i)));
    art.frames = frames.collect();
}

pub struct AlarmWavePlugin;

impl Plugin for AlarmWavePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<RippleMaterial>::default())
            .init_resource::<RippleArt>()
            .add_systems(Startup, load_ripple);
    }
}

/// `FlashBangExplosion.Update` and `Puff.Update`.
#[allow(clippy::too_many_arguments)]
pub fn run_alarm_waves(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    art: Res<RippleArt>,
    fb: PlayerFeedback,
    mut alerts: MessageWriter<Alert>,
    mut rng: Local<u32>,
    mut waves: Query<(Entity, &mut AlarmWave)>,
    mut ripples: Query<(Entity, &mut Ripple, &mut MeshMaterial2d<RippleMaterial>)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut ripple, mut material) in &mut ripples {
        ripple.0 += dt;
        let frame = ripple.frame();
        if frame >= Ripple::FRAMES {
            commands.entity(entity).try_despawn();
        } else if material.0 != art.look(frame) {
            material.0 = art.look(frame);
        }
    }
    let rng = &mut *rng;
    for (entity, mut wave) in &mut waves {
        wave.clock += dt;
        wave.age += dt;
        if wave.clock >= AlarmWave::STEP {
            wave.clock -= AlarmWave::STEP;
            for point in wave.spread(&grid, &mut || next_unit(rng)) {
                let middle = center(point.cell);
                alerts.write(Alert {
                    at: middle - Vec2::Y * TILE * 0.5,
                    reach: Vec2::splat(18.0),
                    hero: None,
                });
                let turn = match point.way {
                    (_, -1) => PI,
                    (1, _) => -FRAC_PI_2,
                    (-1, _) => FRAC_PI_2,
                    _ => 0.0,
                };
                let look = (Mesh2d(art.mesh.clone()), MeshMaterial2d(art.look(0)));
                let z = Z_VFX - 0.5 + middle.x.rem_euclid(97.0) * 1e-3 + middle.y * 1e-5;
                let place = Transform::from_translation(middle.extend(z))
                    .with_rotation(Quat::from_rotation_z(turn));
                commands.spawn((Ripple(0.0), look, place));
            }
        }
        let is_over = wave.used.len() >= AlarmWave::CELLS
            || wave.age > AlarmWave::CELLS as f32 * AlarmWave::STEP;
        if is_over {
            commands.entity(entity).try_despawn();
        }
    }
}
