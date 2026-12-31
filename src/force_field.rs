//! The force field of Satan (`SatanForceField`): it grows, eats the ground, and
//! kills those inside. Its look is the shader `Custom/SatanForcefield`.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

use platformer_core::remote_assets::AssetState;

use crate::assets::{LoadGameArt, bro_audio, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, Z_ENEMY, feet_of};
use crate::flame_worm::{enemy_step, strike_all};
use crate::hanging::chance;
use crate::player::bros::damage_ground;
use crate::player::parachute::{Parachute, knock_hero};
use crate::player::{
    ActiveBroDef, EnemyExplosion, Player, PlayerFeedback, PlayerLife, SPRITE_OFFSET_Y,
};
use crate::terrain::TerrainGrid;
use crate::vehicles::Engine;

/// Before Satan and behind the hero.
const Z_FIELD: f32 = Z_ENEMY + 5.4;
/// `duration` and `health`.
const LIFE: f32 = 16.0;
const HEALTH: i32 = 20;
const START_SCALE: f32 = 0.8;
/// Up to this scale it grows twice as fast.
const YOUNG_SCALE: f32 = 1.4;
/// Up to this one no blow harms it.
const FIRM_SCALE: f32 = 1.2;
/// `damageDelay`: at first it only pushes.
const PUSH_TIME: f32 = 1.0;
/// The last seconds: it fades.
const FADE_TIME: f32 = 0.333;
const DAMAGE: i32 = 15;
const DAMAGE_RATE: f32 = 0.033;
const DIG_DAMAGE: i32 = 25;
const HURT_TIME: f32 = 0.033;

#[derive(Component)]
#[require(Transform, Visibility)]
pub struct ForceField {
    life: f32,
    health: i32,
    scale: f32,
    /// `growSpeed` and `maxScale`.
    pub grow: f32,
    max_scale: f32,
    age: f32,
    blow: f32,
    shake: f32,
    /// `hurtTime`. It is red up to the end of the first blow.
    red: Option<f32>,
    flash: Flash,
}

/// `ForcefieldElectricity`: one of two flashes, its age, and its turn.
#[derive(Default)]
struct Flash {
    kind: usize,
    age: f32,
    turn: f32,
    pause: f32,
}

impl ForceField {
    pub fn shield() -> Self {
        Self {
            life: LIFE,
            health: HEALTH,
            scale: START_SCALE,
            grow: 0.333,
            max_scale: 4.0,
            age: 0.0,
            blow: 0.0,
            shake: 0.0,
            red: None,
            flash: Flash::default(),
        }
    }

    /// `SetMassive`: the one that eats the world.
    pub fn doom(is_hard: bool) -> Self {
        Self {
            life: f32::INFINITY,
            grow: 0.333 * 3.7 * if is_hard { 1.15 * 1.25 } else { 1.0 },
            max_scale: 1000.0,
            ..Self::shield()
        }
    }

    /// `forceFieldWorldDestroyer` (`DoodadType.ForceFieldHell = 87`, `SatanForceField.cs`):
    /// starts at `startScale = 5.0`, `growSpeed = 3.0`, `maxScale = 256.0`,
    /// invulnerable (`isWorldDestroyer`), and immediately calls `SetMassive()`.
    pub fn world_destroyer(is_hard: bool) -> Self {
        Self {
            life: f32::INFINITY,
            scale: 5.0,
            grow: 3.0 * if is_hard { 1.25 } else { 1.0 },
            max_scale: 256.0,
            ..Self::shield()
        }
    }

    fn is_endless(&self) -> bool {
        self.life.is_infinite()
    }

    #[cfg(test)]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The blows have ended it.
    pub fn is_broken(&self) -> bool {
        self.health <= 0
    }

    /// `FadeForceField`.
    pub fn fade(&mut self, fb: &mut PlayerFeedback) {
        if self.life > FADE_TIME {
            self.life = FADE_TIME;
            emit_sfx(&mut fb.sfx, Sfx::FieldDeath);
        }
    }

    fn opacity(&self) -> f32 {
        (self.life / FADE_TIME).min(1.0)
    }
}

/// `Map.PlaceDoodad` for `DoodadType.ForceFieldHell (87)` (`Map.cs:5144-5154`):
/// spawns `forceFieldWorldDestroyer` immediately, shifting its column forward by
/// `first_col - 8` when restarting from a horizontal super checkpoint ahead of it.
pub fn spawn_level_force_fields(
    commands: &mut Commands,
    art: Option<&FieldArt>,
    level: &crate::level::LevelData,
    is_hard: bool,
) {
    const FORCE_FIELD_HELL: u16 = 87;
    for d in &level.doodads {
        if d.dtype != FORCE_FIELD_HELL {
            continue;
        }
        let mut col = d.x;
        if let Some((sc_col, _)) = level.start
            && sc_col > col
        {
            col += level.first_col as i32 - 8;
        }
        let at = Vec2::new(
            col as f32 * crate::parallax::TILE,
            d.y as f32 * crate::parallax::TILE,
        );
        raise_field(commands, art, at, ForceField::world_destroyer(is_hard));
    }
}

pub fn raise_field(
    commands: &mut Commands,
    art: Option<&FieldArt>,
    at: Vec2,
    field: ForceField,
) -> Entity {
    let mut root = commands.spawn(Transform::from_translation(at.extend(Z_FIELD)));
    if field.is_endless() {
        // `SetMassive` starts the hum without a volume.
        root.insert(Engine {
            clip: bro_audio::WORLD_FIELD_HUM[0],
            volume: 0.0,
            pitch: 0.2,
            near: 2000.0,
            far: 5000.0,
            runs: true,
        });
    }
    root.insert(field);
    if let Some(art) = art {
        root.with_children(|parts| {
            let glow = Sprite {
                image: art.glow.clone(),
                custom_size: Some(Vec2::splat(GLOW_SIZE)),
                ..default()
            };
            parts.spawn((FieldPart::Glow, glow, Transform::from_xyz(0.0, 0.0, -0.1)));
            parts.spawn((
                Mesh2d(art.mesh.clone()),
                MeshMaterial2d(art.material.clone()),
            ));
            for side in [-1.0, 1.0] {
                let bolt = Sprite {
                    image: art.lightning.clone(),
                    custom_size: Some(BOLT_SIZE),
                    ..default()
                };
                parts.spawn((FieldPart::Bolt(side), bolt, Visibility::Hidden));
            }
        });
    }
    root.id()
}

/// `SatanForceField.Damage`. Runs before `update_bullets`.
pub fn strike_fields(mut blows: Blows, mut fields: Query<(&mut ForceField, &Transform)>) {
    let mut all: Vec<_> = fields.iter_mut().filter(|(f, _)| f.life > 0.0).collect();
    let shells: Vec<Shell> = all
        .iter()
        .map(|(field, tf)| Shell {
            center: tf.translation.truncate(),
            half: Vec2::ZERO,
            round: 29.0 * field.scale,
        })
        .collect();
    if shells.is_empty() {
        return;
    }
    for (i, damage) in blows.at(&shells) {
        let field = &mut all[i].0;
        if field.is_endless() {
            continue;
        }
        if field.scale > FIRM_SCALE {
            field.health -= damage;
        }
        field.red = Some(HURT_TIME);
        emit_sfx(&mut blows.fb.sfx, Sfx::FieldHit);
    }
}

/// `SatanForceField.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn grow_fields(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    bro: Option<Res<ActiveBroDef>>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    mut heroes: Query<(
        &Transform,
        &mut Player,
        &mut Parachute,
        Option<&mut PlayerLife>,
    )>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut fields: Query<(Entity, &mut ForceField, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut field, tf) in &mut fields {
        let at = tf.translation.truncate();
        let was_whole = field.life > FADE_TIME;
        field.life -= dt;
        field.age += dt;
        if field.is_broken() {
            field.life = field.life.min(1.0);
        }
        if was_whole && field.life <= FADE_TIME {
            emit_sfx(&mut fb.sfx, Sfx::FieldDeath);
        }
        if field.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        if let Some(red) = &mut field.red {
            *red -= dt;
        }
        let growth = field.grow * dt;
        field.scale += growth;
        if field.scale < YOUNG_SCALE {
            field.scale += growth;
        }
        field.scale = field.scale.min(field.max_scale);

        field.shake += dt;
        if field.shake > 0.1 && field.life > 1.0 {
            field.shake -= 0.1;
            // `SortOfFollow.Shake` of 0.22 and 0.15.
            let shake = if field.life > 10.0 { 0.42 } else { 0.35 };
            if let Some(camera) = fb.shake.as_deref_mut() {
                camera.add(shake);
            }
        }

        field.blow += dt;
        if field.blow <= DAMAGE_RATE {
            continue;
        }
        field.blow -= DAMAGE_RATE;
        let digs = (59.0 * field.scale + 6.0) * 0.5;
        damage_ground(&mut grid, &mut fb, at, digs, DIG_DAMAGE);
        let middle = |kind: MookKind, feet: Vec2| feet + Vec2::new(0.0, kind.unit_size().y * 0.5);
        if field.age <= PUSH_TIME && !field.is_broken() {
            let bro_ref = bro.as_deref();
            for (tf, mut player, mut chute, life) in &mut heroes {
                if life.as_deref().is_some_and(|life| life.dead) {
                    continue;
                }
                let feet = feet_of(tf, SPRITE_OFFSET_Y);
                let way = middle(MookKind::Regular, feet) - at;
                if way.length() < 30.0 * field.scale + 7.0 {
                    let force = way / way.length().max(65.0) * 150.0;
                    let force = force + Vec2::Y * 80.0;
                    let (buffs, life) = (fb.buffs.as_deref_mut(), life.map(Mut::into_inner));
                    knock_hero(&mut player, &mut chute, bro_ref, buffs, life, force);
                }
            }
        } else if field.life > FADE_TIME {
            let reach = 30.0 * field.scale + 5.0;
            let nearest_hero = heroes
                .iter()
                .filter(|(.., life)| !life.as_deref().is_some_and(|life| life.dead))
                .map(|(tf, ..)| feet_of(tf, SPRITE_OFFSET_Y))
                .min_by(|a, b| a.distance_squared(at).total_cmp(&b.distance_squared(at)));
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                nearest_hero,
                (DAMAGE, Vec2::new(0.0, 50.0)),
                |kind, feet| middle(kind, feet).distance(at) < reach,
            );
        }
    }
}

/// The quad of the glow, and half a flash.
const GLOW_SIZE: f32 = 74.67;
const BOLT_SIZE: Vec2 = Vec2::new(32.0, 34.0);
const BOLT_CELL: Vec2 = Vec2::new(128.0, 136.0);
const BOLT_FRAME: f32 = 0.1;

#[derive(Component)]
pub enum FieldPart {
    Glow,
    /// The left half (-1) or the right one (1).
    Bolt(f32),
}

/// `SetScale`, `ForcefieldElectricity`, and the sound of the endless one.
#[allow(clippy::type_complexity)]
pub fn draw_fields(
    time: Res<Time>,
    fb: PlayerFeedback,
    art: Option<Res<FieldArt>>,
    materials: Option<ResMut<Assets<FieldMaterial>>>,
    cameras: Query<
        &Transform,
        (
            With<crate::parallax::ParallaxCamera>,
            Without<ForceField>,
            Without<FieldPart>,
        ),
    >,
    mut fields: Query<
        (
            &mut ForceField,
            &mut Transform,
            Option<&mut Engine>,
            &Children,
        ),
        Without<FieldPart>,
    >,
    mut parts: Query<
        (&FieldPart, &mut Transform, &mut Sprite, &mut Visibility),
        Without<ForceField>,
    >,
) {
    let (Some(art), Some(mut materials)) = (art, materials) else {
        return;
    };
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (mut field, mut tf, engine, children) in &mut fields {
        let (scale, opacity) = (field.scale, field.opacity());
        tf.scale = Vec3::new(scale, scale, 1.0);
        if let Some(mut material) = materials.get_mut(&art.material) {
            let is_red = field.red.is_none_or(|left| left > 0.0);
            let red = if is_red { 1.0 } else { 0.0 };
            material.look = Vec4::new(field.age, scale.min(15.0), opacity, red);
        }
        if let (Some(mut engine), Ok(camera)) = (engine, cameras.single()) {
            // The volume grows to 0.5, and falls with the way to its edge.
            let far = (tf.translation.x - camera.translation.x).abs() - (30.0 * scale + 5.0);
            let near = ((370.0 - far.max(0.0)) / 300.0).clamp(0.0, 1.0);
            let grown =
                |from: f32, to: f32, rate: f32| to + (from - to) * (-rate * field.age).exp();
            engine.volume = grown(0.0, 0.5, 0.1) * near;
            engine.pitch = grown(0.2, 1.1, 0.05);
        }

        let seed = field.age * 60.0;
        let flash = &mut field.flash;
        flash.age += dt;
        flash.pause -= dt;
        if flash.pause <= 0.0 {
            *flash = Flash {
                kind: usize::from(chance(seed) < 0.5),
                age: 0.0,
                turn: chance(seed + 1.0) * std::f32::consts::TAU,
                pause: 0.2 + 0.8 * chance(seed + 2.0),
            };
        }
        let frame = (flash.age / BOLT_FRAME) as usize;
        for &child in children {
            let Ok((part, mut tf, mut sprite, mut shown)) = parts.get_mut(child) else {
                continue;
            };
            let FieldPart::Bolt(side) = part else {
                // Additive in the original: 0.62 of the texture x its opacity.
                let light = if opacity < 1.0 { 2.0 * opacity } else { 0.4 };
                sprite.color = Color::WHITE.with_alpha(0.62 * light.min(1.0));
                continue;
            };
            let shows = frame < 3 && opacity >= 1.0;
            *shown = if shows {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            let (edge, half) = if *side < 0.0 { (30.9, 0) } else { (31.85, 3) };
            let turn = Quat::from_rotation_z(flash.turn);
            let away = side * (edge * scale - BOLT_SIZE.x * 0.5) / scale;
            tf.translation = turn * Vec3::X * away + Vec3::Z * 0.1;
            tf.rotation = turn;
            tf.scale = Vec3::new(1.0 / scale, 1.0 / scale, 1.0);
            let corner = BOLT_CELL * Vec2::new((half + frame.min(2)) as f32, flash.kind as f32);
            sprite.rect = Some(Rect::from_corners(corner, corner + BOLT_CELL));
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct FieldMaterial {
    #[uniform(0)]
    look: Vec4,
    #[texture(1)]
    #[sampler(5)]
    pattern: Handle<Image>,
    #[texture(2)]
    bumps: Handle<Image>,
    #[texture(3)]
    mask: Handle<Image>,
    #[texture(4)]
    fresnel: Handle<Image>,
}

impl Material2d for FieldMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/force_field.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Resource)]
pub struct FieldArt {
    mesh: Handle<Mesh>,
    material: Handle<FieldMaterial>,
    glow: Handle<Image>,
    lightning: Handle<Image>,
}

/// `extract_biome_assets.extract_force_field`: the numbers of the vertices and
/// the indices, 9 numbers a vertex, and the indices.
pub fn read_mesh(bytes: &[u8]) -> Option<Mesh> {
    let words = bytes.as_chunks::<4>().0;
    let (head, body) = words.split_at_checked(2)?;
    let [vertices, indices] = [head[0], head[1]].map(|n| u32::from_le_bytes(n) as usize);
    let (vertices, faces) = body.split_at_checked(vertices * 9)?;
    let vertices = vertices.as_chunks::<9>().0.iter();
    let vertices: Vec<[f32; 9]> = vertices.map(|v| v.map(f32::from_le_bytes)).collect();
    let faces: Vec<u32> = faces.iter().copied().map(u32::from_le_bytes).collect();
    if faces.len() != indices {
        return None;
    }
    let all = |pick: fn(&[f32; 9]) -> [f32; 3]| vertices.iter().map(pick).collect::<Vec<_>>();
    let uv: Vec<[f32; 2]> = vertices.iter().map(|v| [v[5], v[6]]).collect();
    // The second coordinates of the texture take the place of a colour.
    let band: Vec<[f32; 4]> = vertices.iter().map(|v| [v[7], v[8], 0.0, 1.0]).collect();
    let usage = RenderAssetUsages::RENDER_WORLD;
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, usage)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, all(|v| [v[0], v[1], 0.0]))
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, all(|v| [v[2], v[3], v[4]]))
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, band)
        .with_inserted_indices(Indices::U32(faces));
    Some(mesh)
}

/// A texture that repeats, with the numbers of the file as they are.
pub fn raw_tiles(mut image: Image) -> Image {
    image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn load_field(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<FieldMaterial>>,
) {
    let root = local_assets_dir().join("biomes/interactive");
    let load = |name: &str| {
        let (w, h, pixels) = read_rgba_file(&root.join(format!("{name}.rgba")))?;
        Ok::<_, String>(rgba_to_image(w, h, pixels, true))
    };
    let read = || -> Result<_, String> {
        let bytes = std::fs::read(root.join("force_field.mesh")).map_err(|e| e.to_string())?;
        let mesh = read_mesh(&bytes).ok_or("force_field.mesh is broken")?;
        let maps = ["field_pattern", "heat_noise", "field_mask", "field_fresnel"];
        let maps = maps.map(|name| load(name).map(raw_tiles));
        Ok((mesh, maps, load("field_glow")?, load("field_lightning")?))
    };
    let (mesh, maps, glow, lightning) = match read() {
        Ok(files) => files,
        Err(err) => {
            error!(%err, "the force field cannot be drawn");
            return;
        }
    };
    let [Ok(pattern), Ok(bumps), Ok(mask), Ok(fresnel)] = maps else {
        error!("the textures of the force field are missing");
        return;
    };
    let material = FieldMaterial {
        look: Vec4::ZERO,
        pattern: images.add(pattern),
        bumps: images.add(bumps),
        mask: images.add(mask),
        fresnel: images.add(fresnel),
    };
    commands.insert_resource(FieldArt {
        mesh: meshes.add(mesh),
        material: materials.add(material),
        glow: images.add(glow),
        lightning: images.add(lightning),
    });
}

pub struct ForceFieldPlugin;

impl Plugin for ForceFieldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<FieldMaterial>::default())
            .add_systems(OnEnter(AssetState::Ready), load_field.in_set(LoadGameArt));
    }
}
