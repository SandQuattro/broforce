//! What is drawn without a picture: meshes with a shader of their own.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::{AssetId, UntypedAssetId};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::sprite_render::{Material2d, MeshMaterial2d};

use crate::alarm_wave::RippleMaterial;
use crate::boss_cutscene::EvilFlagMaterial;
use crate::exit_portal::{SelfLitMaterial, TendrilsMaterial};
use crate::force_field::FieldMaterial;
use crate::layers::OffStage;
use crate::sky_portal::SpiralMaterial;

/// The numbers of the shapes, the same on every machine.
pub const FIELD: u8 = 0;
pub const SPIRAL: u8 = 1;
pub const FLAG: u8 = 2;
pub const TENDRILS: u8 = 3;
/// The first of the shapes that make up a portal.
pub const PORTAL: u8 = 4;
/// The first frame of a ripple.
pub const RIPPLE: u8 = 16;

/// A material whose look changes only in a few numbers.
pub trait Look: Material2d {
    fn numbers(&self) -> Vec<f32>;
    fn set(&mut self, numbers: &[f32]);
}

type Dress = Arc<dyn Fn(&mut World, Entity, &[f32]) + Send + Sync>;

/// The shapes that this game can draw.
#[derive(Resource, Default)]
pub struct Shapes {
    numbers: HashMap<(AssetId<Mesh>, UntypedAssetId), u8>,
    dresses: HashMap<u8, Dress>,
}

impl Shapes {
    pub fn add<M: Look>(&mut self, shape: u8, mesh: &Handle<Mesh>, material: &Handle<M>) {
        let key = (mesh.id(), material.id().untyped());
        self.numbers.insert(key, shape);
        let (mesh, material) = (mesh.clone(), material.clone());
        let dress = move |world: &mut World, entity: Entity, numbers: &[f32]| {
            let mut materials = world.resource_mut::<Assets<M>>();
            if let Some(mut material) = materials.get_mut(&material)
                && material.numbers().len() == numbers.len()
            {
                material.set(numbers);
            }
            let look = (Mesh2d(mesh.clone()), MeshMaterial2d(material.clone()));
            world.entity_mut(entity).insert(look);
        };
        self.dresses.insert(shape, Arc::new(dress));
    }

    /// Gives an entity the look of a shape.
    pub fn dress(world: &mut World, entity: Entity, shape: u8, numbers: &[f32]) {
        let dress = world.resource::<Self>().dresses.get(&shape).cloned();
        match dress {
            Some(dress) => dress(world, entity, numbers),
            None => warn_once!("the host shows a shape that this game does not have"),
        }
    }
}

/// Everything with a material of this kind.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct Dressed<'w, 's, M: Look> {
    materials: Option<Res<'w, Assets<M>>>,
    all: Query<
        'w,
        's,
        (
            Entity,
            &'static Mesh2d,
            &'static MeshMaterial2d<M>,
            &'static GlobalTransform,
            &'static InheritedVisibility,
        ),
        Without<OffStage>,
    >,
}

/// A shape on the stage.
pub struct Seen {
    pub entity: Entity,
    pub shape: u8,
    pub numbers: Vec<f32>,
    pub place: GlobalTransform,
}

impl<M: Look> Dressed<'_, '_, M> {
    fn seen(&self, shapes: &Shapes) -> impl Iterator<Item = Seen> {
        let visible = self.all.iter().filter(|(.., is_visible)| is_visible.get());
        visible.filter_map(|(entity, mesh, material, place, _)| {
            let key = (mesh.0.id(), material.0.id().untyped());
            let look = self.materials.as_deref()?.get(&material.0)?;
            Some(Seen {
                entity,
                shape: *shapes.numbers.get(&key)?,
                numbers: look.numbers(),
                place: *place,
            })
        })
    }
}

/// Every shape on the stage.
#[derive(SystemParam)]
pub struct Figures<'w, 's> {
    shapes: Res<'w, Shapes>,
    fields: Dressed<'w, 's, FieldMaterial>,
    spirals: Dressed<'w, 's, SpiralMaterial>,
    flags: Dressed<'w, 's, EvilFlagMaterial>,
    tendrils: Dressed<'w, 's, TendrilsMaterial>,
    portals: Dressed<'w, 's, SelfLitMaterial>,
    ripples: Dressed<'w, 's, RippleMaterial>,
}

impl Figures<'_, '_> {
    pub fn seen(&self) -> impl Iterator<Item = Seen> {
        let shapes = &*self.shapes;
        self.fields
            .seen(shapes)
            .chain(self.spirals.seen(shapes))
            .chain(self.flags.seen(shapes))
            .chain(self.tendrils.seen(shapes))
            .chain(self.portals.seen(shapes))
            .chain(self.ripples.seen(shapes))
    }
}
