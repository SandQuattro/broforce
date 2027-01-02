//! Boss cutscenes of the original (`LevelEvent` type 2 → `CutsceneController`).
//!
//! `assets/boss_cutscenes.rs` holds the node tree, curves, and sounds of every
//! `BossIntroRoot` card and `Cutscene*` scene; this module plays any of them:
//! - the clip slows down to a stop at `hold_at` (`IntroCutsceneController`), so
//!   the card stays until a button is pressed (`SkippableCutsceneControl`);
//! - scrolling and animated sprites run on their own clock and never stop;
//! - the titles are drawn by a perspective camera (`3DTextCam`) over the sprites.

use bevy::audio::{AudioPlayer, AudioSinkPlayback, PlaybackSettings, Volume};
use bevy::ecs::system::SystemParam;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{Material2d, MeshMaterial2d};

use crate::assets::boss_cutscenes::BOSS_CUTSCENES;
use crate::assets::{load_local_audio, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::MusicPlayer;
use crate::coop::Inputs;
use crate::cutscene::{CutsceneOverlay, CutsceneQueue, CutsceneState, skip_pressed};
use crate::net::mirror::shapes::{self, Look, Shapes};
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::save::GameSettings;

/// The orthographic cutscene camera is always 1.6 units wide.
const STAGE_WIDTH: f32 = 1.6;
const PX_PER_UNIT: f32 = VIEW_HALF_WIDTH * 2.0 / STAGE_WIDTH;
/// `3DTextCam`: depth in front of the stage and focal length at 16:9 (field of
/// view of 30 degrees over a half height of 0.45).
const TITLE_CAM_Z: f32 = 7.411;
const TITLE_FOCAL: f32 = 1.679_423;
const WIDE: f32 = 16.0 / 9.0;

/// Overlay depths, above the HUD like the bro intros.
const Z_BLACK: f32 = 573.9;
const Z_STAGE: f32 = 574.0;
const Z_TITLES: f32 = 590.0;

pub struct BossCutscene {
    /// `CutsceneName` of the original.
    pub id: usize,
    /// `FadeoutFrame`: the clip slows down over the last `slowdown` seconds and
    /// never gets past this time.
    pub hold_at: f32,
    pub slowdown: f32,
    /// `ChangeCutsceneSpeed.NewSpeed` (1.0 when absent).
    pub speed: f32,
    /// `delayBeforeSkippable`.
    pub skip_after: f32,
    pub pause_music: bool,
    /// `SkipCutsceneAfterAnimation` / `LoadNextCutscene`: automatically ends at `hold_at`.
    pub auto_end: bool,
    /// `LoadNextCutscene`: finishes the mission cleanly when the cutscene ends or is skipped.
    pub finish_mission: bool,
    /// Parents come before their children.
    pub nodes: &'static [BossNode],
    pub sounds: &'static [BossSound],
}

/// A `Transform` in Unity axes (z away from the viewer) with its curves.
pub struct BossNode {
    pub parent: Option<usize>,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    pub color: [f32; 4],
    pub visual: Visual,
    pub pos_keys: &'static [(f32, [f32; 3])],
    pub rot_keys: &'static [(f32, [f32; 4])],
    pub scale_keys: &'static [(f32, [f32; 3])],
    pub color_keys: &'static [(f32, [f32; 4])],
    /// `m_IsActive` steps; empty for a node that is always active.
    pub active_keys: &'static [(f32, bool)],
}

impl BossNode {
    pub const EMPTY: Self = Self {
        parent: None,
        pos: [0.0; 3],
        rot: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        color: [1.0; 4],
        visual: Visual::None,
        pos_keys: &[],
        rot_keys: &[],
        scale_keys: &[],
        color_keys: &[],
        active_keys: &[],
    };
}

pub enum Visual {
    None,
    Sprite(BossSprite),
    Flag(BossFlag),
    Title(BossTitle),
    Lightning(BossLightning),
}

pub struct BossSprite {
    pub image: &'static str,
    /// One frame in pixels; frames lie side by side.
    pub cell: [u32; 2],
    /// Size and centre of the quad in units.
    pub size: [f32; 2],
    pub centre: [f32; 2],
    pub frames: u32,
    pub frame_time: f32,
    /// Texture scroll per second in UV units (v upwards).
    pub scroll: [f32; 2],
}

pub struct BossFlag {
    pub image: &'static str,
    pub normals: &'static str,
    pub shadows: &'static str,
    pub size: [f32; 2],
    pub distortion: f32,
    pub normal_scroll: f32,
    pub shadow_scroll: f32,
    pub shadow_width: f32,
    pub shadow_light: f32,
}

/// A title drawn in advance by the extractor as `3DTextCam` sees it at `hold_at`.
pub struct BossTitle {
    pub image: &'static str,
    pub size: [f32; 2],
    /// Centre relative to the projected origin of the node.
    pub centre: [f32; 2],
    /// Scale of the parent times the perspective zoom in that picture.
    pub zoom: f32,
}

/// `ForcefieldElectricity`: strikes one of the bolts at random intervals.
pub struct BossLightning {
    pub gap: [f32; 2],
    /// World scale of the bolt sprites.
    pub size: f32,
    /// The left and right halves of every bolt with their offsets.
    pub bolts: &'static [[([f32; 2], BossSprite); 2]],
    pub sounds: &'static [&'static str],
}

pub struct BossSound {
    pub clip: &'static str,
    pub volume: f32,
    /// Clip time at which the sound starts.
    pub at: f32,
    pub looped: bool,
    /// The pitch follows the clip as it slows down (`SlowmoAudio`).
    pub slowed: bool,
}

pub fn by_id(id: usize) -> Option<&'static BossCutscene> {
    BOSS_CUTSCENES.iter().find(|c| c.id == id)
}

/// Clip speed at clip time `t`.
fn clip_speed(card: &BossCutscene, t: f32) -> f32 {
    if card.slowdown <= 0.0 {
        card.speed
    } else {
        ((card.hold_at - t) / card.slowdown).clamp(0.0, 1.0) * card.speed
    }
}

fn sample<const N: usize>(keys: &[(f32, [f32; N])], rest: [f32; N], t: f32) -> [f32; N] {
    let next = keys.partition_point(|k| k.0 <= t);
    match (next.checked_sub(1).map(|i| &keys[i]), keys.get(next)) {
        (None, None) => rest,
        (Some(k), None) | (None, Some(k)) => k.1,
        (Some((t0, a)), Some((t1, b))) => {
            let f = (t - t0) / (t1 - t0);
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
        }
    }
}

/// Camera-relative matrices of all nodes at clip time `t` in Unity axes; `None`
/// for a node that is inactive or has an inactive ancestor.
fn node_matrices(card: &BossCutscene, t: f32) -> Vec<Option<Mat4>> {
    let mut out: Vec<Option<Mat4>> = Vec::with_capacity(card.nodes.len());
    for node in card.nodes {
        let on = match node.active_keys {
            [] => true,
            keys => keys[keys.partition_point(|k| k.0 <= t).saturating_sub(1)].1,
        };
        let parent = node.parent.map_or(Some(Mat4::IDENTITY), |p| out[p]);
        out.push(parent.filter(|_| on).map(|parent| {
            parent
                * Mat4::from_scale_rotation_translation(
                    sample(node.scale_keys, node.scale, t).into(),
                    Quat::from_array(sample(node.rot_keys, node.rot, t)).normalize(),
                    sample(node.pos_keys, node.pos, t).into(),
                )
        }));
    }
    out
}

/// The matrix as the orthographic camera shows it: rotation about the view axis
/// and scale (negative y for a quad seen from behind), in overlay pixels.
fn flat_transform(m: &Mat4, centre: Vec2, z: f32) -> Transform {
    let (x, y) = (
        m.x_axis.truncate().truncate(),
        m.y_axis.truncate().truncate(),
    );
    let sx = x.length().max(1e-6);
    let sy = x.perp_dot(y) / sx;
    let at = m.transform_point3(centre.extend(0.0)).truncate() * PX_PER_UNIT;
    Transform {
        translation: at.extend(z),
        rotation: Quat::from_rotation_z(x.y.atan2(x.x)),
        scale: Vec3::new(sx, sy, 1.0) * PX_PER_UNIT,
    }
}

/// Unity depths of the stage lie between 7 (near) and 11 (far). `index` keeps
/// quads of equal depth in the order of the tree.
fn stage_z(unity_z: f32, index: usize) -> f32 {
    Z_STAGE + (11.0 - unity_z).clamp(0.0, 4.5) * 3.0 + index as f32 * 0.001
}

/// Pose of the stage that carries title `node`: the second line of a subtitle
/// hangs on the first one, whose own rotation is already in the picture.
fn title_stage(card: &BossCutscene, poses: &[Option<Mat4>], node: usize) -> Mat4 {
    let mut parent = card.nodes[node].parent;
    while let Some(p) = parent
        && matches!(card.nodes[p].visual, Visual::Title(_))
    {
        parent = card.nodes[p].parent;
    }
    parent.and_then(|p| poses[p]).unwrap_or(Mat4::IDENTITY)
}

/// Places a pre-drawn title for the pose of its node; `aspect` is that of the view.
fn title_transform(title: &BossTitle, node: &Mat4, stage: &Mat4, aspect: f32, z: f32) -> Transform {
    let origin = node.w_axis.truncate();
    let perspective = TITLE_FOCAL / (origin.z - TITLE_CAM_Z).max(0.1);
    let axis = stage.x_axis.truncate();
    let zoom = axis.length() * perspective / title.zoom;
    let roll = Quat::from_rotation_z(axis.y.atan2(axis.x));
    // The field of view is vertical, so a taller view shows the titles smaller.
    let px = PX_PER_UNIT * WIDE / aspect;
    let centre = (roll * (Vec2::from(title.centre) * zoom).extend(0.0)).truncate();
    Transform {
        translation: ((origin.truncate() * perspective + centre) * px).extend(z),
        rotation: roll,
        scale: Vec3::new(zoom * px, zoom * px, 1.0),
    }
}

/// Source rectangle of a sprite `seconds` after the start.
fn sprite_rect(sprite: &BossSprite, texture: Vec2, seconds: f32) -> Rect {
    let cell = UVec2::from(sprite.cell).as_vec2();
    let frame = match sprite.frames {
        0 | 1 => 0,
        n => (seconds / sprite.frame_time) as u32 % n,
    };
    let scroll = (Vec2::from(sprite.scroll) * seconds).map(|v| v.rem_euclid(1.0));
    let min = Vec2::new(
        frame as f32 * cell.x + scroll.x * texture.x,
        // Unity measures `v` upwards.
        (1.0 - scroll.y).fract() * texture.y,
    );
    let rect = Rect::from_corners(min, min + cell);
    match sprite.frames {
        0 | 1 => rect,
        // Rounding on the border would show the neighbour cell.
        _ => rect.inflate(-0.02),
    }
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct EvilFlagMaterial {
    #[uniform(0)]
    shade: Vec4,
    #[uniform(0)]
    wave: Vec4,
    #[texture(1)]
    cloth: Handle<Image>,
    #[texture(2)]
    normals: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    shadows: Handle<Image>,
}

impl Material2d for EvilFlagMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/evil_flag.wgsl".into()
    }
}

impl Look for EvilFlagMaterial {
    fn numbers(&self) -> Vec<f32> {
        vec![self.wave.y]
    }

    fn set(&mut self, numbers: &[f32]) {
        self.wave.y = numbers[0];
    }
}

/// All cards show the same one.
#[derive(Resource)]
pub struct EvilFlag {
    mesh: Handle<Mesh>,
    material: Handle<EvilFlagMaterial>,
}

pub fn load_evil_flag(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<EvilFlagMaterial>>,
    mut shapes: ResMut<Shapes>,
) {
    let mut load = |rel: &str| {
        let image = read_picture(rel, repeat())?;
        Some(images.add(image))
    };
    let Some(f) = flags().next() else {
        return;
    };
    let pictures = (load(f.image), load(f.normals), load(f.shadows));
    let (Some(cloth), Some(normals), Some(shadows)) = pictures else {
        return;
    };
    if let Some(mut normals) = images.get_mut(&normals) {
        // They are data, not colours.
        normals.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    }
    let mesh = meshes.add(Rectangle::from_size(f.size.into()));
    let material = materials.add(EvilFlagMaterial {
        shade: Vec4::new(
            f.normal_scroll,
            f.shadow_scroll,
            f.shadow_width,
            f.shadow_light,
        ),
        wave: Vec4::new(f.distortion, 0.0, 0.0, 0.0),
        cloth,
        normals,
        shadows,
    });
    shapes.add(shapes::FLAG, &mesh, &material);
    commands.insert_resource(EvilFlag { mesh, material });
}

fn flags() -> impl Iterator<Item = &'static BossFlag> {
    let nodes = BOSS_CUTSCENES.iter().flat_map(|card| card.nodes);
    nodes.filter_map(|node| match &node.visual {
        Visual::Flag(flag) => Some(flag),
        _ => None,
    })
}

/// The card on screen.
pub struct ActiveBossCard {
    card: &'static BossCutscene,
    /// Clip time, held at `hold_at`.
    clip: f32,
    /// Time since the start.
    seconds: f32,
    /// Sounds that have not started yet.
    waiting: Vec<&'static BossSound>,
    next_strike: f32,
    /// Start time and angle of the last strike of each bolt.
    strikes: [(f32, f32); 2],
    seed: u32,
}

#[derive(Resource, Default)]
pub struct BossCard(pub Option<ActiveBossCard>);

impl BossCard {
    pub fn id(&self) -> Option<usize> {
        self.0.as_ref().map(|run| run.card.id)
    }
}

pub fn no_boss_card(card: Res<BossCard>) -> bool {
    card.0.is_none()
}

/// Drawn part of node `0`, with the size of its texture for sprites.
#[derive(Component)]
pub struct BossPart {
    node: usize,
    texture: Vec2,
}

/// Half `half` of bolt `bolt` of the lightning node `node`.
#[derive(Component)]
pub struct BossBolt {
    node: usize,
    bolt: usize,
    half: usize,
}

#[derive(Component)]
pub struct BossSoundPlayer {
    slowed: bool,
}

#[derive(SystemParam)]
pub struct BossAudio<'w, 's> {
    server: Option<Res<'w, AssetServer>>,
    settings: Option<Res<'w, GameSettings>>,
    music: Query<'w, 's, &'static AudioSink, (With<MusicPlayer>, Without<BossSoundPlayer>)>,
    sounds: Query<
        'w,
        's,
        (Entity, Option<&'static AudioSink>, &'static BossSoundPlayer),
        Without<MusicPlayer>,
    >,
}

impl BossAudio<'_, '_> {
    fn play(&self, commands: &mut Commands, clip: &str, volume: f32, looped: bool, slowed: bool) {
        let Some(server) = self.server.as_deref() else {
            return;
        };
        let scale = self.settings.as_deref().map_or(1.0, |s| s.volume_scale());
        let settings = if looped {
            PlaybackSettings::LOOP
        } else {
            PlaybackSettings::DESPAWN
        };
        commands.spawn((
            AudioPlayer::new(load_local_audio(server, clip)),
            settings.with_volume(Volume::Linear(volume * scale)),
            BossSoundPlayer { slowed },
        ));
    }
}

#[derive(SystemParam)]
pub struct BossStage<'w> {
    images: ResMut<'w, Assets<Image>>,
    flag: Option<Res<'w, EvilFlag>>,
}

impl BossStage<'_> {
    fn load(&mut self, rel: &str, sampler: ImageSampler) -> Option<(Handle<Image>, Vec2)> {
        let image = read_picture(rel, sampler)?;
        let size = image.size_f32();
        Some((self.images.add(image), size))
    }
}

fn read_picture(rel: &str, sampler: ImageSampler) -> Option<Image> {
    let (w, h, px) = read_rgba_file(&local_assets_dir().join(rel))
        .map_err(|err| error!(%err, "missing boss cutscene picture"))
        .ok()?;
    let mut image = rgba_to_image(w, h, px, false);
    image.sampler = sampler;
    Some(image)
}

fn repeat() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::nearest()
    })
}

/// Shows the queued boss card. Leaves ids of bro intros in the queue.
#[allow(clippy::too_many_arguments)]
pub fn start_boss_cutscene(
    mut commands: Commands,
    mut queue: ResMut<CutsceneQueue>,
    mut state: ResMut<CutsceneState>,
    mut active: ResMut<BossCard>,
    mut stage: BossStage,
    audio: BossAudio,
    time: Res<Time>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
) {
    let Some(card) = queue.0.and_then(by_id) else {
        return;
    };
    let Ok(cam) = cam_q.single() else {
        return;
    };
    queue.0 = None;

    let mut parts = Vec::new();
    for (node, spec) in card.nodes.iter().enumerate() {
        match &spec.visual {
            Visual::None => {}
            Visual::Sprite(s) => {
                let sampler = if s.scroll == [0.0; 2] {
                    ImageSampler::nearest()
                } else {
                    repeat()
                };
                if let Some((image, texture)) = stage.load(s.image, sampler) {
                    let sprite = Sprite {
                        image,
                        custom_size: Some(s.size.into()),
                        ..default()
                    };
                    parts.push(commands.spawn((sprite, BossPart { node, texture })).id());
                }
            }
            Visual::Title(t) => {
                if let Some((image, texture)) = stage.load(t.image, ImageSampler::linear()) {
                    let sprite = Sprite {
                        image,
                        custom_size: Some(t.size.into()),
                        ..default()
                    };
                    parts.push(commands.spawn((sprite, BossPart { node, texture })).id());
                }
            }
            Visual::Flag(_) => {
                let Some(flag) = &stage.flag else {
                    continue;
                };
                let look = (
                    Mesh2d(flag.mesh.clone()),
                    MeshMaterial2d(flag.material.clone()),
                );
                let texture = Vec2::ONE;
                parts.push(commands.spawn((look, BossPart { node, texture })).id());
            }
            Visual::Lightning(l) => {
                for (bolt, halves) in l.bolts.iter().enumerate() {
                    for (half, (_, s)) in halves.iter().enumerate() {
                        let Some((image, _)) = stage.load(s.image, ImageSampler::nearest()) else {
                            continue;
                        };
                        let sprite = Sprite {
                            image,
                            custom_size: Some(s.size.into()),
                            ..default()
                        };
                        let bolt = BossBolt { node, bolt, half };
                        parts.push(commands.spawn((sprite, bolt)).id());
                    }
                }
            }
        }
    }
    let black = stage
        .images
        .add(rgba_to_image(1, 1, vec![0, 0, 0, 255], false));
    let backdrop = Sprite {
        image: black,
        custom_size: Some(Vec2::splat(VIEW_HALF_WIDTH * 4.0)),
        ..default()
    };
    parts.push(
        commands
            .spawn((backdrop, Transform::from_xyz(0.0, 0.0, Z_BLACK)))
            .id(),
    );
    for &part in &parts {
        // `update_boss_cutscene` poses it later in this frame.
        commands.entity(part).insert(CutsceneOverlay);
    }
    commands.entity(cam).add_children(&parts);

    if card.pause_music {
        audio.music.iter().for_each(|sink| sink.pause());
    }
    state.active = true;
    state.timer = 0.0;
    active.0 = Some(ActiveBossCard {
        card,
        clip: 0.0,
        seconds: 0.0,
        waiting: card.sounds.iter().collect(),
        next_strike: 0.0,
        strikes: [(f32::NEG_INFINITY, 0.0); 2],
        seed: time.elapsed().subsec_nanos() | 1,
    });
}

impl ActiveBossCard {
    /// Uniform in `0..1` (xorshift).
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// `ForcefieldElectricity.Update`; returns the sound of a new strike.
    fn strike(&mut self, l: &BossLightning) -> Option<&'static str> {
        if self.seconds < self.next_strike {
            return None;
        }
        self.next_strike = self.seconds + l.gap[0].lerp(l.gap[1], self.random());
        let bolt = (self.random() * l.bolts.len() as f32) as usize;
        let angle = (self.random() * 2.0 - 1.0) * std::f32::consts::PI;
        self.strikes[bolt] = (self.seconds, angle);
        Some(l.sounds[(self.random() * l.sounds.len() as f32) as usize])
    }
}

type PartQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        &'static mut Visibility,
        Option<&'static mut Sprite>,
        Option<&'static BossPart>,
        Option<&'static BossBolt>,
        Option<&'static MeshMaterial2d<EvilFlagMaterial>>,
    ),
    Or<(With<BossPart>, With<BossBolt>)>,
>;

/// Runs the card and ends it on a button press.
#[allow(clippy::too_many_arguments)]
pub fn update_boss_cutscene(
    mut commands: Commands,
    time: Res<Time>,
    mut active: ResMut<BossCard>,
    mut state: ResMut<CutsceneState>,
    inputs: Inputs,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    audio: BossAudio,
    mut cues: Option<ResMut<Messages<crate::triggers::LevelCue>>>,
    mut flags: Option<ResMut<Assets<EvilFlagMaterial>>>,
    cam_q: Query<&Projection, With<ParallaxCamera>>,
    overlays: Query<Entity, With<CutsceneOverlay>>,
    mut parts: PartQuery,
) {
    let Some(run) = active.0.as_mut() else {
        return;
    };
    let card = run.card;
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let skipped = run.seconds > card.skip_after && skip_pressed(&inputs, keys.as_deref());
    let finished_clip = card.auto_end && run.clip >= card.hold_at;
    // A restarted level or clears `state.active`.
    if skipped || finished_clip || !state.active {
        let should_finish = card.finish_mission
            && state.active
            && (skipped || finished_clip)
            && std::env::var_os("BF_CUTSCENE").is_none();
        state.active = false;
        active.0 = None;
        for e in overlays.iter().chain(audio.sounds.iter().map(|s| s.0)) {
            commands.entity(e).try_despawn();
        }
        audio.music.iter().for_each(|sink| sink.play());
        if should_finish && let Some(cues) = cues.as_deref_mut() {
            cues.write(crate::triggers::LevelCue { kind: 7, arg: 1 });
        }
        return;
    }

    let speed = clip_speed(card, run.clip);
    let nodes = node_matrices(card, run.clip);
    let clip = run.clip;
    run.waiting.retain(|s| {
        if s.at <= clip {
            audio.play(&mut commands, s.clip, s.volume, s.looped, s.slowed);
        }
        s.at > clip
    });
    for (_, sink, player) in &audio.sounds {
        if let Some(sink) = sink.filter(|_| player.slowed) {
            // The clip only approaches its end, so the pitch never reaches zero.
            if speed > 0.02 {
                sink.set_speed(speed);
            } else {
                sink.pause();
            }
        }
    }
    for (node, spec) in card.nodes.iter().enumerate() {
        if let Visual::Lightning(l) = &spec.visual
            && nodes[node].is_some()
            && let Some(clip) = run.strike(l)
        {
            audio.play(&mut commands, clip, 1.0, false, false);
        }
    }

    let aspect = match cam_q.single() {
        Ok(Projection::Orthographic(o)) if o.area.height() > 0.0 => {
            o.area.width() / o.area.height()
        }
        _ => WIDE,
    };
    for (mut tf, mut vis, sprite, part, bolt, flag) in &mut parts {
        let Some(node) = part.map(|p| p.node).or(bolt.map(|b| b.node)) else {
            continue;
        };
        let Some(m) = &nodes[node] else {
            *vis = Visibility::Hidden;
            continue;
        };
        *vis = Visibility::Inherited;
        let z = stage_z(m.w_axis.z, node);
        let [r, g, b, a] = sample(
            card.nodes[node].color_keys,
            card.nodes[node].color,
            run.clip,
        );
        let tint = Color::srgba(r, g, b, a);
        match (&card.nodes[node].visual, sprite) {
            (Visual::Sprite(s), Some(mut sprite)) => {
                *tf = flat_transform(m, s.centre.into(), z);
                let texture = part.map_or(Vec2::ONE, |p| p.texture);
                sprite.rect = Some(sprite_rect(s, texture, run.seconds));
                sprite.color = tint;
            }
            (Visual::Title(t), Some(_)) => {
                let stage = title_stage(card, &nodes, node);
                let z = Z_TITLES + node as f32 * 0.01;
                *tf = title_transform(t, m, &stage, aspect, z);
            }
            (Visual::Flag(_), _) => {
                *tf = flat_transform(m, Vec2::ZERO, z);
                if let (Some(flags), Some(flag)) = (flags.as_deref_mut(), flag)
                    && let Some(mut material) = flags.get_mut(&flag.0)
                {
                    material.wave.y = run.seconds;
                }
            }
            (Visual::Lightning(l), Some(mut sprite)) => {
                let Some(b) = bolt else { continue };
                let (offset, half) = &l.bolts[b.bolt][b.half];
                let (start, angle) = run.strikes[b.bolt];
                let age = run.seconds - start;
                if age >= half.frame_time * half.frames as f32 {
                    *vis = Visibility::Hidden;
                    continue;
                }
                let spin = Mat4::from_rotation_z(angle);
                let at = (*m * spin).transform_point3(Vec2::from(*offset).extend(0.0));
                let quad =
                    Mat4::from_translation(at) * spin * Mat4::from_scale(Vec3::splat(l.size));
                *tf = flat_transform(&quad, half.centre.into(), z);
                sprite.rect = Some(sprite_rect(half, Vec2::ONE, age));
            }
            _ => {}
        }
    }
    run.clip = (run.clip + dt * speed).min(card.hold_at);
    run.seconds += dt;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::PlayerInput;
    use crate::level::{TriggerActionDef, parse_level};
    use std::time::Duration;

    const HEAVY: usize = 105;
    const FORCEFIELD: usize = 115;

    fn app(id: usize) -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Image>>()
            .init_resource::<CutsceneState>()
            .init_resource::<BossCard>()
            .init_resource::<PlayerInput>()
            .insert_resource(CutsceneQueue(Some(id)))
            .add_systems(Update, (start_boss_cutscene, update_boss_cutscene).chain());
        app.world_mut().spawn((
            ParallaxCamera,
            Projection::Orthographic(OrthographicProjection::default_2d()),
        ));
        app
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 60.0).round() as u32 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
    }

    fn press(app: &mut App) {
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        run(app, 1.0 / 60.0);
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = false;
    }

    fn showing(app: &App) -> bool {
        app.world().resource::<CutsceneState>().active
    }

    fn overlays(app: &mut App) -> usize {
        let mut q = app.world_mut().query::<&CutsceneOverlay>();
        q.iter(app.world()).count()
    }

    /// Node whose picture path ends with `suffix`.
    fn node_of(card: &BossCutscene, suffix: &str) -> usize {
        let matches = |v: &Visual| match v {
            Visual::Sprite(s) => s.image.ends_with(suffix),
            Visual::Title(t) => t.image.ends_with(suffix),
            _ => false,
        };
        let found = card.nodes.iter().position(|n| matches(&n.visual));
        found.unwrap_or_else(|| panic!("no node draws {suffix}"))
    }

    #[test]
    fn card_holds_until_a_button_is_pressed_after_the_first_second() {
        let mut app = app(HEAVY);
        run(&mut app, 0.5);
        assert!(showing(&app) && overlays(&mut app) > 5);
        press(&mut app);
        assert!(showing(&app), "presses in the first second are ignored");
        run(&mut app, 20.0);
        assert!(showing(&app), "the clip stops, the card stays");
        press(&mut app);
        assert!(!showing(&app));
        assert_eq!(overlays(&mut app), 0, "the overlay goes with the card");
        assert!(app.world().resource::<BossCard>().0.is_none());
    }

    #[test]
    fn restarting_the_level_removes_the_card() {
        let mut app = app(HEAVY);
        run(&mut app, 0.5);
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        run(&mut app, 0.1);
        assert_eq!(overlays(&mut app), 0);
        assert!(app.world().resource::<BossCard>().0.is_none());
    }

    #[test]
    fn ids_of_bro_intros_stay_in_the_queue() {
        let mut app = app(3);
        run(&mut app, 0.1);
        assert_eq!(app.world().resource::<CutsceneQueue>().0, Some(3));
        assert!(!showing(&app));
    }

    #[test]
    fn heavy_card_slams_in_like_the_heavy_intro_clip() {
        let card = by_id(HEAVY).unwrap();
        let figure = node_of(card, "heavy_figure.rgba");
        let title = node_of(card, "heavy_title.rgba");
        let at = |node: usize, t: f32| node_matrices(card, t)[node].unwrap().w_axis;
        // The stage is 0.9 units high, the picture stands on its bottom edge.
        assert!(
            at(figure, 0.0).y < -1.5,
            "the figure starts below the screen"
        );
        assert!((at(figure, 0.6).y + 0.443 * 1.07).abs() < 0.02);
        assert!(
            at(title, 0.5).x > 0.8,
            "the title waits right of the screen"
        );
        assert!(
            at(title, 1.0).x.abs() < 0.1,
            "and is in place after a second"
        );
    }

    #[test]
    fn title_is_drawn_unscaled_at_the_end_of_the_clip() {
        for card in BOSS_CUTSCENES {
            let nodes = node_matrices(card, card.hold_at);
            for (i, node) in card.nodes.iter().enumerate() {
                let Visual::Title(title) = &node.visual else {
                    continue;
                };
                let stage = title_stage(card, &nodes, i);
                let tf = title_transform(title, &nodes[i].unwrap(), &stage, WIDE, 0.0);
                assert!(tf.rotation.z.abs() < 0.001, "{} is rolled", title.image);
                assert!(
                    (tf.scale.x / PX_PER_UNIT - 1.0).abs() < 0.01,
                    "{}: {}",
                    title.image,
                    tf.scale.x
                );
                let half = Vec2::from(title.size) * 0.5 * PX_PER_UNIT;
                let at = tf.translation.truncate().abs();
                assert!(
                    at.x + half.x < VIEW_HALF_WIDTH + 8.0 && at.y + half.y < 128.0,
                    "{} leaves the screen: {at} {half}",
                    title.image
                );
            }
        }
    }

    #[test]
    fn forcefield_scene_swaps_its_stages() {
        let card = by_id(FORCEFIELD).unwrap();
        let bros = node_of(card, "lookup_figure.rgba");
        let field = node_of(card, "forcefield_figure.rgba");
        let early = node_matrices(card, 1.0);
        let late = node_matrices(card, 1.3);
        assert!(early[bros].is_some() && early[field].is_none());
        assert!(late[bros].is_none() && late[field].is_some());
    }

    #[test]
    fn scrolling_and_animated_sprites_step_through_their_texture() {
        let card = by_id(HEAVY).unwrap();
        let Visual::Sprite(figure) = &card.nodes[node_of(card, "heavy_figure.rgba")].visual else {
            unreachable!()
        };
        let sheet = Vec2::new(2048.0, 256.0);
        // `spriteAnimRateFramesWidth` = (0.12, 4, 128).
        let cell = |seconds| {
            let rect = sprite_rect(figure, sheet, seconds);
            // Never exactly on the border, where the neighbour cell shines through.
            assert!(rect.min.x.fract() > 0.0 && rect.max.x.fract() > 0.0);
            rect.min.x.floor()
        };
        assert_eq!([cell(0.0), cell(0.3), cell(0.5)], [0.0, 1024.0, 0.0]);
        let Visual::Sprite(bar) = &card.nodes[node_of(card, "letterbox.rgba")].visual else {
            unreachable!()
        };
        let torn = Vec2::new(2048.0, 128.0);
        assert_eq!(sprite_rect(bar, torn, 0.5).min, Vec2::new(1536.0, 0.0));
    }

    #[test]
    fn every_cutscene_called_by_the_levels_has_a_card() {
        let Ok(dir) = std::fs::read_dir(local_assets_dir().join("levels")) else {
            return;
        };
        let mut called = Vec::new();
        for file in dir.flatten().map(|f| f.path()) {
            if file.extension().is_none_or(|e| e != "full") {
                continue;
            }
            let level = parse_level(&std::fs::read_to_string(&file).unwrap()).unwrap();
            for action in level.triggers.iter().flat_map(|t| &t.actions) {
                if let TriggerActionDef::LevelEvent {
                    action_type: 2,
                    cutscene,
                    ..
                } = action
                {
                    called.push(*cutscene as usize);
                }
            }
        }
        called.sort();
        called.dedup();
        let missing: Vec<_> = called.iter().filter(|&&id| by_id(id).is_none()).collect();
        assert!(missing.is_empty(), "{missing:?}");
        assert_eq!(called.len(), 34);
    }

    #[test]
    fn camera_still_shows_the_boss_when_its_card_starts() {
        let Ok(dir) = std::fs::read_dir(local_assets_dir().join("levels")) else {
            return;
        };
        let mut checked = 0;
        for file in dir.flatten().map(|f| f.path()) {
            if file.extension().is_none_or(|e| e != "full") {
                continue;
            }
            let level = parse_level(&std::fs::read_to_string(&file).unwrap()).unwrap();
            for trigger in &level.triggers {
                let card_at = trigger.actions.iter().find_map(|a| match a {
                    TriggerActionDef::LevelEvent {
                        delay,
                        action_type: 2,
                        ..
                    } => Some(*delay),
                    _ => None,
                });
                let camera_until = trigger.actions.iter().filter_map(|a| match a {
                    TriggerActionDef::CameraMove { delay, legs, .. } => {
                        Some(delay + legs.iter().map(|l| l.seconds).sum::<f32>())
                    }
                    _ => None,
                });
                let camera_until = camera_until.fold(0.0, f32::max);
                if let (Some(card_at), true) = (card_at, camera_until > 0.0) {
                    checked += 1;
                    assert!(
                        camera_until >= card_at,
                        "{}: {camera_until} < {card_at}",
                        file.display()
                    );
                }
            }
        }
        assert_eq!(checked, 19);
    }

    #[test]
    fn all_pictures_and_sounds_are_extracted() {
        let root = local_assets_dir();
        if !root.join("cutscenes/boss").exists() {
            return;
        }
        for card in BOSS_CUTSCENES {
            let mut files: Vec<&str> = card.sounds.iter().map(|s| s.clip).collect();
            for node in card.nodes {
                match &node.visual {
                    Visual::None => {}
                    Visual::Sprite(s) => files.push(s.image),
                    Visual::Title(t) => files.push(t.image),
                    Visual::Flag(f) => files.extend([f.image, f.normals, f.shadows]),
                    Visual::Lightning(l) => {
                        files.extend(l.sounds);
                        files.extend(l.bolts.iter().flatten().map(|(_, s)| s.image));
                    }
                }
            }
            for file in files {
                assert!(root.join(file).exists(), "cutscene {}: {file}", card.id);
            }
        }
    }
}
