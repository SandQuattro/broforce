//! The meshes, the textures, and the materials of the globe. All numbers stay
//! in the left-handed space of the original; the camera of the map mirrors
//! the picture.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, Face, FrontFace,
    RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureFormat,
    TextureViewDescriptor, TextureViewDimension,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline};

use super::clips::Clip;
use super::shadows;
use super::ssao;
use crate::assets::world_map::{Blend, Emitter, LIT, Lit};
use crate::assets::{load_image, local_assets_dir};

/// The numbers of the shaders; which ones count follows from the paint.
#[derive(Debug, Clone, Copy, Default, ShaderType)]
pub struct Look {
    pub colour: Vec4,
    /// The dark side; the alpha below which nothing is drawn.
    pub shadow: Vec4,
    /// The colour of the edge of the globe and its power.
    pub rim: Vec4,
    pub shine: Vec4,
    /// What a shadow leaves.
    pub dim: Vec4,
    /// The scale of the texture and its speed; for the dust the speed and the
    /// strength of the bends; for a land that changes the share of the new one.
    pub tiles: Vec4,
    /// The helicopter that bends the trees.
    pub helicopter: Vec4,
}

/// The shader of a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Paint {
    /// `Custom/Fake3D` and its variants.
    Lit,
    /// `Custom/Fake3DTree`.
    Tree,
    /// `Custom/Fake3DTransition`.
    Changing,
    /// `Custom/PixelWater`.
    Water,
    /// `Custom/MapBorder`.
    Border,
    /// `Custom/Spritesheet-2layer`.
    Waves,
    /// `Custom/ScrollingTexture`.
    Dust,
    /// `Custom/wavingFlag`.
    Cloth,
    /// `Custom/backgroundTransparent`.
    Backdrop,
    /// `Particles/Additive`.
    Glow,
    /// `Custom/GeneralUI`.
    Scanned,
    /// The shaders of the particles.
    Specks(Blend),
    /// `Custom/ScrollingTendrils`.
    Tendrils,
    /// `Particles/Multiply`.
    Shade,
    /// `Custom/PortalGlow`.
    Halo,
    /// `Custom/BurningMasked`.
    Pentagram,
}

impl Paint {
    /// What the picture and what is behind it are multiplied by, unless it is
    /// `Blend SrcAlpha OneMinusSrcAlpha`.
    fn factors(self) -> Option<(BlendFactor, BlendFactor)> {
        use BlendFactor::{One, OneMinusSrcAlpha, Src, SrcAlpha, Zero};
        match self {
            Self::Border | Self::Waves | Self::Pentagram => Some((One, One)),
            Self::Shade => Some((Zero, Src)),
            Self::Glow | Self::Specks(Blend::Added) => Some((SrcAlpha, One)),
            Self::Halo | Self::Specks(Blend::Premultiplied) => Some((One, OneMinusSrcAlpha)),
            _ => None,
        }
    }

    /// These cast shadows too.
    fn is_solid(self) -> bool {
        matches!(
            self,
            Self::Lit | Self::Tree | Self::Changing | Self::Water | Self::Cloth
        )
    }

    fn entry_points(self) -> (&'static str, &'static str) {
        match self {
            Self::Lit | Self::Tree => ("solid", "lit"),
            Self::Changing => ("solid", "changing"),
            Self::Water => ("solid", "water"),
            Self::Border | Self::Glow => ("solid", "plain"),
            Self::Waves => ("solid", "waves"),
            Self::Dust => ("solid", "dust"),
            Self::Cloth => ("cloth", "plain"),
            Self::Backdrop => ("backdrop", "plain"),
            Self::Scanned => ("solid", "scanned"),
            Self::Specks(_) => ("solid", "specks"),
            Self::Tendrils => ("solid", "tendrils"),
            Self::Shade => ("solid", "shade"),
            Self::Halo => ("solid", "halo"),
            Self::Pentagram => ("solid", "pentagram"),
        }
    }

    /// The queue of the shader; in the same queue the farther from the camera
    /// comes first. The steps are wider than the globe, as Bevy adds the place.
    fn order(self) -> f32 {
        match self {
            Self::Backdrop => -20.0,
            Self::Dust => -15.0,
            Self::Border | Self::Tendrils => -10.0,
            Self::Specks(_) => 10.0,
            Self::Shade => 20.0,
            Self::Halo => 50.0,
            // The closest to the camera.
            Self::Glow => 80.0,
            Self::Pentagram => 100.0,
            _ => 0.0,
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(Paint)]
pub struct MapMaterial {
    #[uniform(0)]
    pub look: Look,
    #[texture(1)]
    #[sampler(2)]
    pub picture: Handle<Image>,
    /// The light baked into the globe, or the bends of the dust.
    #[texture(3)]
    #[sampler(4)]
    pub light: Option<Handle<Image>>,
    #[texture(5)]
    pub bumps_1: Option<Handle<Image>>,
    #[texture(6)]
    pub bumps_2: Option<Handle<Image>>,
    #[texture(7, dimension = "cube")]
    pub sky: Option<Handle<Image>>,
    #[texture(8, filterable = false)]
    pub shadows: Option<Handle<Image>>,
    pub paint: Paint,
    /// What has more is drawn over what has less.
    pub order: f32,
}

impl From<&MapMaterial> for Paint {
    fn from(material: &MapMaterial) -> Self {
        material.paint
    }
}

/// The second coordinates of the texture and the four numbers that are the
/// colour of a vertex or the tangent of the water.
const LIGHT_UV: bevy::mesh::MeshVertexAttribute = Mesh::ATTRIBUTE_UV_1;
const EXTRA: bevy::mesh::MeshVertexAttribute = Mesh::ATTRIBUTE_COLOR;

impl Material2d for MapMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/world_map.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/world_map.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        if self.paint.is_solid() {
            AlphaMode2d::Opaque
        } else {
            AlphaMode2d::Blend
        }
    }

    fn depth_bias(&self) -> f32 {
        self.order
    }

    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let paint = key.bind_group_data;
        let vertices = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            LIGHT_UV.at_shader_location(3),
            EXTRA.at_shader_location(4),
        ])?;
        descriptor.vertex.buffers = vec![vertices];
        let (vertex, fragment) = paint.entry_points();
        descriptor.vertex.entry_point = Some(vertex.into());
        if paint == Paint::Tree {
            descriptor.vertex.shader_defs.push("SWAYS".into());
        }
        // The front of a triangle of Unity runs clockwise.
        descriptor.primitive.front_face = FrontFace::Cw;
        if matches!(
            paint,
            Paint::Lit | Paint::Changing | Paint::Water | Paint::Border | Paint::Halo
        ) {
            descriptor.primitive.cull_mode = Some(Face::Back);
        }
        if let Some(part) = &mut descriptor.fragment {
            let fmt = key.mesh_key.target_format();
            let fragment = if fmt == shadows::NEARNESS {
                "nearness"
            } else if fmt == ssao::DEPTH_FORMAT {
                "view_depth"
            } else {
                fragment
            };
            part.entry_point = Some(fragment.into());
            if let Some((src_factor, dst_factor)) = paint.factors()
                && let Some(Some(target)) = part.targets.first_mut()
            {
                target.blend = Some(BlendState {
                    color: BlendComponent {
                        src_factor,
                        dst_factor,
                        operation: BlendOperation::Add,
                    },
                    alpha: BlendComponent::OVER,
                });
            }
        }
        Ok(())
    }
}

/// `BMSH`: the vertices with fourteen numbers each, then the triangles.
fn read_mesh(bytes: &[u8]) -> Option<Mesh> {
    let words = bytes.strip_prefix(b"BMSH")?.as_chunks::<4>().0;
    let (head, body) = words.split_at_checked(2)?;
    let [vertices, indices] = [head[0], head[1]].map(|n| u32::from_le_bytes(n) as usize);
    let (vertices, faces) = body.split_at_checked(vertices * 14)?;
    let faces: Vec<u32> = faces.iter().copied().map(u32::from_le_bytes).collect();
    let count = vertices.len() / 14;
    if faces.len() != indices || faces.iter().any(|&i| i as usize >= count) {
        return None;
    }
    let vertices: Vec<[f32; 14]> = vertices
        .as_chunks::<14>()
        .0
        .iter()
        .map(|v| v.map(f32::from_le_bytes))
        .collect();
    fn part<const N: usize>(vertices: &[[f32; 14]], from: usize) -> Vec<[f32; N]> {
        let pick = |v: &[f32; 14]| std::array::from_fn(|i| v[from + i]);
        vertices.iter().map(pick).collect()
    }
    let usage = RenderAssetUsages::RENDER_WORLD;
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, usage)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, part::<3>(&vertices, 0))
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, part::<3>(&vertices, 3))
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, part::<2>(&vertices, 6))
        .with_inserted_attribute(LIGHT_UV, part::<2>(&vertices, 8))
        .with_inserted_attribute(EXTRA, part::<4>(&vertices, 10))
        .with_inserted_indices(Indices::U32(faces));
    Some(mesh)
}

/// The corners of a quad in the order of [`quads`], from its lower left one.
pub const CORNERS: [Vec2; 4] = [Vec2::ZERO, Vec2::Y, Vec2::ONE, Vec2::X];

/// Quads of four vertices each.
pub fn quads(places: Vec<Vec3>, uv: Vec<Vec2>, colours: Vec<Vec4>) -> Mesh {
    let count = places.len();
    let first = (0..count as u32).step_by(4);
    let faces = first.flat_map(|i| [i, i + 1, i + 2, i, i + 2, i + 3]);
    let usage = RenderAssetUsages::RENDER_WORLD;
    Mesh::new(PrimitiveTopology::TriangleList, usage)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, -1.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(LIGHT_UV, vec![[-1.0; 2]; count])
        .with_inserted_attribute(EXTRA, colours)
        .with_inserted_indices(Indices::U32(faces.collect()))
}

/// A mesh that is not seen: it may not be without vertices.
pub fn nothing() -> Mesh {
    quad(Vec2::ZERO)
}

/// A rectangle in the plane of the screen, with its middle in the origin.
fn quad(size: Vec2) -> Mesh {
    let places = CORNERS.map(|corner| ((corner - 0.5) * size).extend(0.0));
    quads(places.to_vec(), CORNERS.to_vec(), vec![WHITE; 4])
}

fn map_dir() -> PathBuf {
    local_assets_dir().join("map")
}

fn read(file: &str) -> Result<Vec<u8>, String> {
    let path = map_dir().join(file);
    std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
}

fn load_mesh(name: &str) -> Result<Mesh, String> {
    read_mesh(&read(&format!("{name}.mesh"))?).ok_or(format!("the mesh {name} is broken"))
}

fn load_clip(name: &str, parts: usize) -> Result<Clip, String> {
    let clip = Clip::read(&read(&format!("{name}.clip"))?);
    clip.filter(|clip| clip.parts == parts)
        .ok_or(format!("the clip {name} is broken"))
}

/// The collision of a territory: the number of triangles, then their corners.
fn read_hull(bytes: &[u8]) -> Option<Vec<[Vec3; 3]>> {
    let (count, corners) = bytes.split_first_chunk::<4>()?;
    let numbers = corners.as_chunks::<4>().0.iter().copied();
    let numbers: Vec<f32> = numbers.map(f32::from_le_bytes).collect();
    let corners = numbers.as_chunks::<3>().0.iter().copied();
    let corners: Vec<Vec3> = corners.map(Vec3::from_array).collect();
    let triangles = corners.as_chunks::<3>().0.to_vec();
    (triangles.len() == u32::from_le_bytes(*count) as usize).then_some(triangles)
}

pub fn load_hull(id: &str) -> Result<Vec<[Vec3; 3]>, String> {
    read_hull(&read(&format!("{id}.hit"))?).ok_or(format!("the collision of {id} is broken"))
}

/// The few textures that the original smooths.
fn is_smooth(name: &str) -> bool {
    name.ends_with("glow")
        || name.starts_with("desertscroll")
        || name.starts_with("portalpenta")
        || [
            "lightmap",
            "portaldot",
            "portalexplodering",
            "portaltendrilsnormal",
            "whitecircle",
        ]
        .contains(&name)
}

/// What has been loaded for the map stays for the next time.
#[derive(Resource, Default)]
pub struct Shelf {
    meshes: HashMap<String, Handle<Mesh>>,
    /// As the numbers of the files, for the shaders of the globe.
    pictures: HashMap<String, Handle<Image>>,
    /// As colours, for the sprites of the interface.
    sprites: HashMap<String, Handle<Image>>,
    materials: HashMap<String, Handle<MapMaterial>>,
    clips: HashMap<String, Arc<Clip>>,
}

/// The meshes, the pictures, and the materials of the map by their names in
/// the original.
#[derive(SystemParam)]
pub struct Art<'w> {
    shelf: ResMut<'w, Shelf>,
    meshes: ResMut<'w, Assets<Mesh>>,
    images: ResMut<'w, Assets<Image>>,
    pub materials: ResMut<'w, Assets<MapMaterial>>,
}

impl Art<'_> {
    pub fn mesh(&mut self, name: &str) -> Handle<Mesh> {
        let load = || {
            let mesh = load_mesh(name).unwrap_or_else(|err| {
                error!(%err, "a piece of the globe is missing");
                nothing()
            });
            self.meshes.add(mesh)
        };
        let known = self.shelf.meshes.entry(name.into());
        known.or_insert_with(load).clone()
    }

    /// A clip for a figure with so many moving parts.
    pub fn clip(&mut self, name: &str, parts: usize) -> Arc<Clip> {
        let load = || {
            let clip = load_clip(name, parts).unwrap_or_else(|err| {
                error!(%err, "a figure of the map stands still");
                Clip::still(parts)
            });
            Arc::new(clip)
        };
        let known = self.shelf.clips.entry(name.into());
        known.or_insert_with(load).clone()
    }

    pub fn quad(&mut self, size: Vec2) -> Handle<Mesh> {
        self.meshes.add(quad(size))
    }

    fn picture(&mut self, name: &str) -> Handle<Image> {
        let load = || {
            let image = load_image(&map_dir(), &format!("{name}.rgba"), false);
            self.images.add(as_numbers(image, name))
        };
        let known = self.shelf.pictures.entry(name.into());
        known.or_insert_with(load).clone()
    }

    /// What the light sees.
    pub fn shadows(&mut self) -> Handle<Image> {
        let known = self.shelf.pictures.entry("shadows".into());
        known
            .or_insert_with(|| self.images.add(shadows::picture()))
            .clone()
    }

    /// Linear view-space depth of opaque globe meshes for SSAO.
    pub fn view_depth(&mut self) -> Handle<Image> {
        let known = self.shelf.pictures.entry("view_depth".into());
        known
            .or_insert_with(|| self.images.add(ssao::depth_picture()))
            .clone()
    }

    /// Whether a material casts shadows: the flat grass does not.
    pub fn casts(&self, material: &Handle<MapMaterial>) -> bool {
        let is_grass = self.shelf.materials.get("grassplane") == Some(material);
        let material = self.materials.get(material);
        !is_grass && material.is_some_and(|material| material.paint.is_solid())
    }

    pub fn sprite(&mut self, name: &str, smooth: bool) -> Handle<Image> {
        let load = || {
            let image = load_image(&map_dir(), &format!("{name}.rgba"), smooth);
            self.images.add(image)
        };
        let known = self.shelf.sprites.entry(name.into());
        known.or_insert_with(load).clone()
    }

    pub fn material(&mut self, name: &str) -> Handle<MapMaterial> {
        if let Some(known) = self.shelf.materials.get(name) {
            return known.clone();
        }
        let mut made = match LIT.iter().find(|lit| lit.name == name) {
            Some(lit) => MapMaterial::lit(lit, self.picture(lit.texture)),
            None => match name {
                "water" => MapMaterial {
                    bumps_1: Some(self.picture("waternormal1")),
                    bumps_2: Some(self.picture("waternormal2")),
                    sky: Some(self.picture("waterreflect")),
                    ..MapMaterial::new(Paint::Water, WATER, self.picture("water"))
                },
                "waves" => MapMaterial::new(Paint::Waves, tint(HALF), self.picture("wavesnoise")),
                "mapborder" => {
                    MapMaterial::new(Paint::Border, border(WHITE), self.picture("borderchecker"))
                }
                "mapborder_yellow" => MapMaterial::new(
                    Paint::Border,
                    border(Vec4::new(0.6838, 0.3658, 0.0251, 1.0)),
                    self.picture("borderchecker"),
                ),
                "desertscrollafrica" => self.dust(0.12, AFRICA, "desertscrolldistortafrica"),
                "desertscrollaustralasia" => self.dust(0.09, AUSTRALASIA, "desertscrolldistort"),
                "snowamerica" => self.dust(0.12, SNOW, "desertscrolldistort"),
                "wavingflag" => MapMaterial::new(Paint::Cloth, tint(WHITE), self.picture("usflag")),
                "backgroundglow" => {
                    MapMaterial::new(Paint::Backdrop, tint(BLUE_GLOW), self.picture("blueglow"))
                }
                "worldglow" => MapMaterial::new(Paint::Glow, tint(GLOW), self.picture("worldglow")),
                "portal_tendrils" => MapMaterial {
                    light: Some(self.picture("portaltendrilsnormal")),
                    bumps_1: Some(self.picture("portaltendrilsmask")),
                    ..self.plain(Paint::Tendrils, "portaltendrils")
                },
                "portal_background" => self.plain(Paint::Shade, "portalbackground"),
                "portal_ring" => MapMaterial {
                    order: 30.0,
                    ..self.plain(Paint::Specks(Blend::Premultiplied), "portalexplodering")
                },
                "portal_glow" => self.plain(Paint::Halo, "portalpentaramp"),
                "portal_pentagram" => MapMaterial {
                    light: Some(self.picture("portalpentamask")),
                    bumps_1: Some(self.picture("portalpentanoise1")),
                    bumps_2: Some(self.picture("portalpentanoise2")),
                    ..self.plain(Paint::Pentagram, "portalpentaramp")
                },
                _ => {
                    error!(name, "unknown material of the map");
                    MapMaterial::new(Paint::Glow, tint(WHITE), self.picture(name))
                }
            },
        };
        if matches!(made.paint, Paint::Lit | Paint::Tree | Paint::Water) {
            made.light = Some(self.picture("lightmap"));
            made.shadows = Some(self.shadows());
        }
        let handle = self.materials.add(made);
        self.shelf.materials.insert(name.into(), handle.clone());
        handle
    }

    /// `rect` is a part of the sheet of the general, from below, in shares.
    pub fn general(&mut self, rect: Vec4) -> Handle<MapMaterial> {
        let look = Look {
            tiles: rect,
            ..default()
        };
        let sheet = self.picture("general");
        self.materials
            .add(MapMaterial::new(Paint::Scanned, look, sheet))
    }

    /// With all its numbers in the shader.
    fn plain(&mut self, paint: Paint, picture: &str) -> MapMaterial {
        MapMaterial::new(paint, Look::default(), self.picture(picture))
    }

    pub fn specks(&mut self, kind: &Emitter, order: f32) -> Handle<MapMaterial> {
        let specks = self.plain(Paint::Specks(kind.blend), kind.picture);
        self.materials.add(MapMaterial { order, ..specks })
    }

    /// `continentsAlienTransition` and `continentsBurningTransition`, one for
    /// each change.
    pub fn changing_land(&mut self, kind: &str) -> Handle<MapMaterial> {
        let name = format!("continents{kind}transition");
        let old = self.material(&name);
        let made = self.materials.get(&old).cloned().map(|old| MapMaterial {
            paint: Paint::Changing,
            light: Some(self.picture("lightmap")),
            bumps_1: Some(self.picture(&format!("continents{kind}"))),
            bumps_2: Some(self.picture(&format!("{kind}transitiontexture"))),
            ..old
        });
        made.map_or(old, |made| self.materials.add(made))
    }

    /// The trees bend under the helicopter.
    pub fn bend_trees(&mut self, helicopter: Vec3) {
        for (_, material) in self.materials.iter_mut() {
            if material.paint == Paint::Tree {
                material.look.helicopter = helicopter.extend(0.0);
            }
        }
    }

    fn dust(&mut self, bend: f32, colour: Vec4, bends: &str) -> MapMaterial {
        let look = Look {
            tiles: Vec4::new(-0.2, 0.2, bend, 0.0),
            ..tint(colour)
        };
        MapMaterial {
            light: Some(self.picture(bends)),
            ..MapMaterial::new(Paint::Dust, look, self.picture("desertscroll"))
        }
    }
}

const WHITE: Vec4 = Vec4::ONE;
/// `_Color` of the waves.
const HALF: Vec4 = Vec4::new(0.502, 0.502, 0.502, 1.0);
const AFRICA: Vec4 = Vec4::new(0.7843, 0.6429, 0.3783, 0.9922);
const AUSTRALASIA: Vec4 = Vec4::new(0.7804, 0.5539, 0.2754, 0.7098);
const SNOW: Vec4 = Vec4::new(0.7699, 0.8272, 0.835, 0.9922);
const BLUE_GLOW: Vec4 = Vec4::new(0.0581, 0.1632, 0.3529, 0.4431);
/// `_TintColor`, which the shader doubles.
const GLOW: Vec4 = Vec4::new(0.0722, 0.3272, 0.3382, 1.004);
const WATER: Look = Look {
    // `_LightCol`, `_ShadowCol`, `_FresCol`, and `_HighlightCol`.
    colour: Vec4::new(0.502, 0.502, 0.502, 1.0),
    shadow: Vec4::new(0.1922, 0.1922, 0.1922, 0.0),
    rim: Vec4::new(0.0841, 0.2281, 0.2784, 1.49),
    shine: Vec4::new(0.8706, 0.7997, 0.7374, 1.0),
    dim: Vec4::new(0.6608, 0.7233, 0.7765, 0.0),
    tiles: Vec4::ZERO,
    helicopter: Vec4::ZERO,
};

fn tint(colour: Vec4) -> Look {
    Look {
        colour,
        tiles: Vec4::new(1.0, 1.0, 0.0, 0.0),
        ..default()
    }
}

/// Dashes that run along the border.
fn border(colour: Vec4) -> Look {
    Look {
        tiles: Vec4::new(1.0, 25.0, 0.0, 1.8),
        ..tint(colour)
    }
}

impl MapMaterial {
    fn new(paint: Paint, look: Look, picture: Handle<Image>) -> Self {
        Self {
            look,
            picture,
            light: None,
            bumps_1: None,
            bumps_2: None,
            sky: None,
            shadows: None,
            paint,
            order: paint.order(),
        }
    }

    fn lit(lit: &Lit, picture: Handle<Image>) -> Self {
        let look = Look {
            colour: Vec3::from(lit.colour).extend(1.0),
            shadow: Vec3::from(lit.shadow).extend(lit.cut),
            rim: lit.rim.into(),
            shine: lit.shine.into(),
            dim: Vec3::from(lit.cast).extend(0.0),
            ..default()
        };
        let paint = if lit.sways { Paint::Tree } else { Paint::Lit };
        Self::new(paint, look, picture)
    }
}

/// Keeps the numbers of the file, and lets the texture repeat.
fn as_numbers(mut image: Image, name: &str) -> Image {
    image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    let sampler = match is_smooth(name) {
        true => ImageSamplerDescriptor::linear(),
        false => ImageSamplerDescriptor::nearest(),
    };
    if name == "waterreflect" {
        let faces = image.height() / image.width();
        if let Err(err) = image.reinterpret_stacked_2d_as_array(faces) {
            error!(%err, "the sky of the water is broken");
        }
        image.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        return image;
    }
    let edge = match name {
        "portalbackground" | "portalpentaramp" => ImageAddressMode::ClampToEdge,
        _ => ImageAddressMode::Repeat,
    };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: edge,
        address_mode_v: edge,
        ..sampler
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::world_map::{PIECES, TERRITORIES};

    #[test]
    fn every_piece_of_the_globe_can_be_read() {
        let moving = [
            "helicopter",
            "main_rotor",
            "side_rotor",
            "flag_pole",
            "flag",
            "mook",
            "xeno",
            "xeno_tail",
            "gull",
            "gull_wing_l",
            "gull_wing_r",
        ];
        let still = PIECES
            .iter()
            .map(|(group, name)| format!("{group}__{name}"));
        for name in moving.map(String::from).into_iter().chain(still) {
            let mesh = load_mesh(&name).unwrap();
            assert!(mesh.count_vertices() > 0, "{name}");
        }
        let clips = [("mook", 1), ("xeno", 2)]
            .map(|(who, parts)| ["bounce", "dive"].map(|clip| (format!("{who}_{clip}"), parts)));
        let wings = ["gull_flap", "gull_glide"].map(|clip| (clip.into(), 2));
        for (name, parts) in clips.into_iter().flatten().chain(wings) {
            assert!(load_clip(&name, parts).is_ok(), "{name}");
            assert!(load_clip(&name, parts + 1).is_err(), "{name}");
        }
        for def in TERRITORIES {
            let hull = load_hull(def.id).unwrap();
            assert!(hull.len() >= 50, "{}", def.id);
        }
    }

    #[test]
    fn a_mesh_with_a_wrong_index_is_refused() {
        let file = |index: u32| {
            let mut bytes = b"BMSH".to_vec();
            bytes.extend([1u32, 3].map(u32::to_le_bytes).concat());
            bytes.extend([0f32; 14].map(f32::to_le_bytes).concat());
            bytes.extend([0, 0, index].map(u32::to_le_bytes).concat());
            bytes
        };
        assert!(read_mesh(&file(0)).is_some());
        assert!(read_mesh(&file(1)).is_none());
        assert!(read_mesh(&file(0)[..70]).is_none());
        assert!(read_mesh(b"").is_none());
    }
}
