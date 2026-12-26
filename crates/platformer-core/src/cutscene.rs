//! Data-driven, letterboxed cutscenes: `.cutscene.json` loading and playback.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::sprite_render::{AlphaMode2d, ColorMaterial, MeshMaterial2d};
use bevy::text::{FontSize, TextBounds};

use crate::assets::PngAssetCache;
use crate::camera::{CameraRig, resolve_viewport_size};
use crate::curve::sample_curve;
use crate::json::{JsonError, JsonValue, parse_json};

/// Requests playback of a cutscene from the [`CutsceneLibrary`].
#[derive(Message, Debug, Clone)]
pub struct PlayCutsceneEvent {
    pub id: String,
}

/// Written once when a cutscene ends.
#[derive(Message, Debug, Clone)]
pub struct CutsceneFinishedEvent {
    pub id: String,
    pub skipped: bool,
}

/// Skip request of the current frame, cleared by [`update_cutscene_director`].
#[derive(Resource, Default, Debug, Clone)]
pub struct CutsceneInput {
    pub skip_just_pressed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CutsceneLoadError {
    Io(String),
    Json(JsonError),
    InvalidField(String),
}

impl fmt::Display for CutsceneLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "cannot read the cutscene: {err}"),
            Self::Json(err) => write!(f, "invalid cutscene JSON: {err}"),
            Self::InvalidField(err) => write!(f, "invalid cutscene field: {err}"),
        }
    }
}

impl std::error::Error for CutsceneLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(err) => Some(err),
            Self::Io(_) | Self::InvalidField(_) => None,
        }
    }
}

/// A parsed cutscene. Curves are `(seconds, value)` keys sorted by time.
#[derive(Debug, Clone, PartialEq)]
pub struct CutsceneDef {
    pub id: String,
    pub duration: f32,
    pub skip_lock: f32,
    pub letterbox_height: f32,
    pub backdrop_color: [f32; 4],
    pub camera_zoom: Vec<(f32, f32)>,
    pub fade: Vec<(f32, f32)>,
    pub layers: Vec<CutsceneLayer>,
    pub dialogue: Vec<DialogueLine>,
    pub sfx: Vec<SfxCue>,
}

/// A stage element. Higher `z` draws on top.
#[derive(Debug, Clone, PartialEq)]
pub enum CutsceneLayer {
    Sprite {
        image: PathBuf,
        size: Vec2,
        z: f32,
        x: Vec<(f32, f32)>,
        y: Vec<(f32, f32)>,
        alpha: Vec<(f32, f32)>,
    },
    Vector {
        z: f32,
        x: Vec<(f32, f32)>,
        y: Vec<(f32, f32)>,
        frames: Vec<VectorFrame>,
    },
}

/// Polygons shown from `t` until the next frame.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorFrame {
    pub t: f32,
    pub polygons: Vec<VectorPolygon>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VectorPolygon {
    pub color: [f32; 4],
    pub points: Vec<Vec2>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DialogueLine {
    pub start: f32,
    pub end: f32,
    pub speaker: String,
    pub text: String,
    pub chars_per_sec: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SfxCue {
    pub t: f32,
    pub path: PathBuf,
}

/// Cutscenes by id, each with the directory its asset paths are relative to.
#[derive(Resource, Default, Debug, Clone)]
pub struct CutsceneLibrary {
    entries: HashMap<String, (CutsceneDef, PathBuf)>,
}

/// The playback state.
#[derive(Resource, Default, Debug)]
pub struct CutsceneDirector {
    pub active: Option<ActiveCutscene>,
    /// True during the frame in which a cutscene ended.
    pub ended_this_frame: bool,
}

impl CutsceneDirector {
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }
}

/// Snapshot of the playing cutscene, unaffected by later library changes.
#[derive(Debug)]
pub struct ActiveCutscene {
    pub id: String,
    pub def: CutsceneDef,
    pub base_dir: PathBuf,
    pub elapsed: f32,
    /// One per `def.sfx` cue; `None` for a cue that cannot play.
    pub sfx_handles: Vec<Option<Handle<AudioSource>>>,
    pub sfx_fired: Vec<bool>,
    /// `None` when no camera existed at the start.
    overlay: Option<Overlay>,
}

/// Entities of the on-screen overlay.
#[derive(Debug)]
struct Overlay {
    backdrop: Entity,
    stage_root: Entity,
    letterbox_top: Entity,
    letterbox_bottom: Entity,
    fade: Entity,
    speaker: Entity,
    body: Entity,
    items: Vec<StageItem>,
}

/// A stage primitive of `def.layers[layer]`.
#[derive(Debug)]
struct StageItem {
    entity: Entity,
    layer: usize,
    /// The vector frame it belongs to; `None` for a sprite.
    frame: Option<usize>,
}

/// Root of an overlay element; its children go with it.
#[derive(Component)]
pub struct CutsceneOverlay;

#[derive(Component)]
pub struct CutsceneSfxEntity;

#[derive(Component)]
pub struct CutsceneBackdrop;

/// Parent of the stage primitives; carries the zoom.
#[derive(Component)]
pub struct CutsceneStageRoot;

#[derive(Component)]
pub struct LetterboxTop;

#[derive(Component)]
pub struct LetterboxBottom;

#[derive(Component)]
pub struct BlackFade;

#[derive(Component)]
pub struct DialogueSpeaker;

#[derive(Component)]
pub struct DialogueBody;

/// Largest accepted polygon: ear clipping is cubic in the vertex count.
const MAX_POLYGON_POINTS: usize = 512;
/// Primitives that fit the stage `z` band `[505, 555)`.
const MAX_STAGE_PRIMITIVES: usize = 4_999;
const STAGE_Z_STEP: f32 = 0.01;
/// Text is rasterized large and scaled down to stay crisp on a zoomed camera.
const TEXT_SCALE: f32 = 0.25;
const TEXT_FONT_SIZE: f32 = 32.0;
/// Gap between the screen edge and the dialogue, and the speaker line height.
const TEXT_MARGIN: Vec2 = Vec2::new(10.0, 3.0);
const SPEAKER_HEIGHT: f32 = 10.0;

impl CutsceneLibrary {
    /// Loads a `.cutscene.json` file and returns its id. An existing entry with
    /// that id is replaced; a failed load changes nothing.
    pub fn load_file(&mut self, path: &Path) -> Result<String, CutsceneLoadError> {
        let (def, base_dir) = load_cutscene_file(path)?;
        let id = def.id.clone();
        self.insert(def, base_dir);
        Ok(id)
    }

    pub fn insert(&mut self, def: CutsceneDef, base_dir: PathBuf) {
        self.entries.insert(def.id.clone(), (def, base_dir));
    }

    pub fn get(&self, id: &str) -> Option<(&CutsceneDef, &Path)> {
        let (def, base_dir) = self.entries.get(id)?;
        Some((def, base_dir))
    }
}

/// Reads a cutscene and the directory its asset paths are relative to.
pub fn load_cutscene_file(path: &Path) -> Result<(CutsceneDef, PathBuf), CutsceneLoadError> {
    let json = std::fs::read_to_string(path)
        .map_err(|err| CutsceneLoadError::Io(format!("{}: {err}", path.display())))?;
    let base_dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
    Ok((parse_cutscene_json(&json)?, base_dir))
}

pub fn parse_cutscene_json(json: &str) -> Result<CutsceneDef, CutsceneLoadError> {
    let root = parse_json(json).map_err(CutsceneLoadError::Json)?;
    let root = object(&root, "cutscene")?;

    let id = string(required(root, "id")?, "id")?;
    if id.is_empty() {
        return Err(invalid("`id` must not be empty"));
    }
    let duration = number(required(root, "duration")?, "duration")?;
    if duration <= 0.0 {
        return Err(invalid("`duration` must be positive"));
    }
    let skip_lock = number_or(root, "skip_lock", 0.45)?;
    let letterbox_height = number_or(root, "letterbox_height", 32.0)?;
    if skip_lock < 0.0 || letterbox_height < 0.0 {
        return Err(invalid(
            "`skip_lock` and `letterbox_height` must not be negative",
        ));
    }

    Ok(CutsceneDef {
        id,
        duration,
        skip_lock,
        letterbox_height,
        backdrop_color: root
            .get("backdrop_color")
            .map_or(Ok([0.0, 0.0, 0.0, 0.92]), |v| numbers(v, "backdrop_color"))?,
        camera_zoom: curve(root, "camera_zoom", 1.0)?,
        fade: curve(root, "fade", 0.0)?,
        layers: list(root, "layers", parse_layer)?,
        dialogue: list(root, "dialogue", parse_dialogue)?,
        sfx: list(root, "sfx", parse_sfx)?,
    })
}

type Object = BTreeMap<String, JsonValue>;

fn invalid(message: impl Into<String>) -> CutsceneLoadError {
    CutsceneLoadError::InvalidField(message.into())
}

fn object<'a>(value: &'a JsonValue, name: &str) -> Result<&'a Object, CutsceneLoadError> {
    value
        .as_object()
        .ok_or_else(|| invalid(format!("`{name}` must be an object")))
}

fn array<'a>(value: &'a JsonValue, name: &str) -> Result<&'a [JsonValue], CutsceneLoadError> {
    value
        .as_array()
        .ok_or_else(|| invalid(format!("`{name}` must be an array")))
}

fn required<'a>(object: &'a Object, name: &str) -> Result<&'a JsonValue, CutsceneLoadError> {
    object
        .get(name)
        .ok_or_else(|| invalid(format!("`{name}` is missing")))
}

fn string(value: &JsonValue, name: &str) -> Result<String, CutsceneLoadError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| invalid(format!("`{name}` must be a string")))
}

/// A number that stays finite as `f32`.
fn number(value: &JsonValue, name: &str) -> Result<f32, CutsceneLoadError> {
    value
        .as_f64()
        .map(|n| n as f32)
        .filter(|n| n.is_finite())
        .ok_or_else(|| invalid(format!("`{name}` must be a finite number")))
}

fn number_or(object: &Object, name: &str, default: f32) -> Result<f32, CutsceneLoadError> {
    object.get(name).map_or(Ok(default), |v| number(v, name))
}

fn numbers<const N: usize>(value: &JsonValue, name: &str) -> Result<[f32; N], CutsceneLoadError> {
    let items = array(value, name)?;
    let wrong_length = || invalid(format!("`{name}` must hold {N} numbers"));
    if items.len() != N {
        return Err(wrong_length());
    }
    let values = items
        .iter()
        .map(|item| number(item, name))
        .collect::<Result<Vec<_>, _>>()?;
    values.try_into().map_err(|_| wrong_length())
}

/// The optional array `name`, each item parsed by `parse`.
fn list<T>(
    object: &Object,
    name: &str,
    parse: fn(&JsonValue) -> Result<T, CutsceneLoadError>,
) -> Result<Vec<T>, CutsceneLoadError> {
    object.get(name).map_or(Ok(Vec::new()), |value| {
        array(value, name)?.iter().map(parse).collect()
    })
}

/// The `[[t, value], ..]` curve `name` sorted by time, or a constant `default`.
fn curve(object: &Object, name: &str, default: f32) -> Result<Vec<(f32, f32)>, CutsceneLoadError> {
    let Some(value) = object.get(name) else {
        return Ok(vec![(0.0, default)]);
    };
    let mut keys = array(value, name)?
        .iter()
        .map(|key| numbers(key, name).map(|[t, v]| (t, v)))
        .collect::<Result<Vec<_>, _>>()?;
    if keys.is_empty() {
        return Err(invalid(format!("`{name}` must not be empty")));
    }
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(keys)
}

fn parse_layer(value: &JsonValue) -> Result<CutsceneLayer, CutsceneLoadError> {
    let layer = object(value, "layers")?;
    let z = number_or(layer, "z", 0.0)?;
    let x = curve(layer, "x", 0.0)?;
    let y = curve(layer, "y", 0.0)?;
    match string(required(layer, "type")?, "type")?.as_str() {
        "sprite" => {
            let size = Vec2::from_array(numbers(required(layer, "size")?, "size")?);
            if size.min_element() <= 0.0 {
                return Err(invalid("`size` must be positive"));
            }
            Ok(CutsceneLayer::Sprite {
                image: string(required(layer, "image")?, "image")?.into(),
                size,
                z,
                x,
                y,
                alpha: curve(layer, "alpha", 1.0)?,
            })
        }
        "vector" => {
            required(layer, "frames")?;
            let mut frames = list(layer, "frames", parse_frame)?;
            if frames.is_empty() {
                return Err(invalid("`frames` must not be empty"));
            }
            // The sort is stable, so the last of equal times wins below.
            frames.sort_by(|a, b| a.t.total_cmp(&b.t));
            let mut unique: Vec<VectorFrame> = Vec::with_capacity(frames.len());
            for frame in frames {
                match unique.last_mut() {
                    Some(last) if last.t == frame.t => *last = frame,
                    _ => unique.push(frame),
                }
            }
            Ok(CutsceneLayer::Vector {
                z,
                x,
                y,
                frames: unique,
            })
        }
        other => Err(invalid(format!("unknown layer `type` {other:?}"))),
    }
}

fn parse_frame(value: &JsonValue) -> Result<VectorFrame, CutsceneLoadError> {
    let frame = object(value, "frames")?;
    required(frame, "polygons")?;
    Ok(VectorFrame {
        t: number(required(frame, "t")?, "t")?,
        polygons: list(frame, "polygons", parse_polygon)?,
    })
}

fn parse_polygon(value: &JsonValue) -> Result<VectorPolygon, CutsceneLoadError> {
    let polygon = object(value, "polygons")?;
    let points = array(required(polygon, "points")?, "points")?;
    if points.len() > MAX_POLYGON_POINTS {
        return Err(invalid(format!(
            "`points` must hold at most {MAX_POLYGON_POINTS} vertices"
        )));
    }
    Ok(VectorPolygon {
        color: numbers(required(polygon, "color")?, "color")?,
        points: points
            .iter()
            .map(|point| numbers(point, "points").map(Vec2::from_array))
            .collect::<Result<_, _>>()?,
    })
}

fn parse_dialogue(value: &JsonValue) -> Result<DialogueLine, CutsceneLoadError> {
    let line = object(value, "dialogue")?;
    let start = number(required(line, "start")?, "start")?;
    let end = number(required(line, "end")?, "end")?;
    let chars_per_sec = number_or(line, "chars_per_sec", 32.0)?;
    if end < start {
        return Err(invalid("`end` must not precede `start`"));
    }
    if chars_per_sec <= 0.0 {
        return Err(invalid("`chars_per_sec` must be positive"));
    }
    Ok(DialogueLine {
        start,
        end,
        speaker: line
            .get("speaker")
            .map_or(Ok(String::new()), |v| string(v, "speaker"))?,
        text: string(required(line, "text")?, "text")?,
        chars_per_sec,
    })
}

fn parse_sfx(value: &JsonValue) -> Result<SfxCue, CutsceneLoadError> {
    let cue = object(value, "sfx")?;
    Ok(SfxCue {
        t: number(required(cue, "t")?, "t")?,
        path: string(required(cue, "path")?, "path")?.into(),
    })
}

/// Splits a simple polygon of either winding into CCW triangles of indices into
/// `points`. Returns `None` for fewer than 3 vertices, zero area, or a polygon
/// that runs out of ears because it crosses itself.
pub fn triangulate_polygon(points: &[Vec2]) -> Option<Vec<[usize; 3]>> {
    let count = points.len();
    if count < 3 {
        return None;
    }
    let area: f32 = (0..count)
        .map(|i| points[i].perp_dot(points[(i + 1) % count]))
        .sum();
    if !area.is_finite() || area == 0.0 {
        return None;
    }
    let mut remaining: Vec<usize> = (0..count).collect();
    if area < 0.0 {
        remaining.reverse();
    }

    let mut triangles = Vec::with_capacity(count - 2);
    let mut current = 0;
    let mut failed_checks = 0;
    while remaining.len() > 2 {
        let len = remaining.len();
        if failed_checks >= len {
            warn!("cannot triangulate a self-intersecting polygon of {count} vertices");
            return None;
        }
        current %= len;
        let ear = [
            remaining[(current + len - 1) % len],
            remaining[current],
            remaining[(current + 1) % len],
        ];
        let [a, b, c] = ear.map(|i| points[i]);
        let turn = (b - a).perp_dot(c - b);
        // A straight or repeated vertex is dropped without a triangle.
        if turn == 0.0 || (turn > 0.0 && is_empty_triangle([a, b, c], points, &remaining)) {
            if turn > 0.0 {
                triangles.push(ear);
            }
            remaining.remove(current);
            failed_checks = 0;
        } else {
            current += 1;
            failed_checks += 1;
        }
    }
    (!triangles.is_empty()).then_some(triangles)
}

/// Whether no other remaining vertex lies inside or on the CCW triangle.
fn is_empty_triangle(corners: [Vec2; 3], points: &[Vec2], remaining: &[usize]) -> bool {
    let [a, b, c] = corners;
    remaining.iter().map(|&i| points[i]).all(|p| {
        corners.contains(&p)
            || (b - a).perp_dot(p - a) < 0.0
            || (c - b).perp_dot(p - b) < 0.0
            || (a - c).perp_dot(p - c) < 0.0
    })
}

/// Checks that `bytes` is a PCM WAV that playback can decode.
///
/// Bevy unwraps the decoder of an [`AudioSource`], so anything `hound` rejects
/// would panic. Chunks are walked the way `hound` walks them: it skips no pad
/// byte after an odd-sized chunk.
pub fn validate_pcm_wav(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF WAVE file".to_owned());
    }
    let mut rest = &bytes[12..];
    let mut block_align = None;
    loop {
        let Some((header, body)) = rest.split_at_checked(8) else {
            return Err("no `data` chunk".to_owned());
        };
        let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let Some((chunk, next)) = body.split_at_checked(len) else {
            return Err("a chunk is longer than the file".to_owned());
        };
        match &header[..4] {
            b"fmt " => block_align = Some(validate_fmt_chunk(chunk)?),
            b"fact" if len != 4 => return Err(format!("`fact` chunk of {len} bytes")),
            b"data" => {
                let Some(align) = block_align else {
                    return Err("`data` precedes `fmt `".to_owned());
                };
                if len == 0 || !len.is_multiple_of(align) {
                    return Err(format!("`data` holds {len} bytes, not whole frames"));
                }
                return Ok(());
            }
            _ => {}
        }
        rest = next;
    }
}

/// Returns the frame size in bytes.
fn validate_fmt_chunk(chunk: &[u8]) -> Result<usize, String> {
    if !matches!(chunk.len(), 16 | 18 | 40) {
        return Err(format!("`fmt ` chunk of {} bytes", chunk.len()));
    }
    let short = |at: usize| u16::from_le_bytes([chunk[at], chunk[at + 1]]);
    let long = |at: usize| u32::from(short(at)) | (u32::from(short(at + 2)) << 16);
    let (format, channels, rate) = (short(0), short(2), long(4));
    let (byte_rate, block_align, bits) = (long(8), short(12), short(14));
    if format != 1 {
        return Err(format!("audio format {format} is not PCM"));
    }
    if !(1..=2).contains(&channels) || !(8_000..=96_000).contains(&rate) || !matches!(bits, 8 | 16)
    {
        return Err(format!(
            "unsupported layout: {channels} channels, {rate} Hz, {bits} bits"
        ));
    }
    if block_align != channels * (bits / 8) || byte_rate != rate * u32::from(block_align) {
        return Err("inconsistent block align or byte rate".to_owned());
    }
    Ok(usize::from(block_align))
}

/// The part of `line` typed by `elapsed`, in whole characters.
fn typed_text(line: &DialogueLine, elapsed: f32) -> String {
    // A negative count saturates to zero.
    let typed = ((elapsed - line.start) * line.chars_per_sec) as usize;
    line.text.chars().take(typed).collect()
}

/// Render assets, each absent in a headless app.
struct RenderAssets<'a> {
    images: Option<&'a mut Assets<Image>>,
    png_cache: Option<&'a mut PngAssetCache>,
    meshes: Option<&'a mut Assets<Mesh>>,
    materials: Option<&'a mut Assets<ColorMaterial>>,
}

/// Starts the requested cutscene unless one is already playing.
#[allow(clippy::too_many_arguments)]
pub fn start_cutscene_director(
    mut events: MessageReader<PlayCutsceneEvent>,
    library: Res<CutsceneLibrary>,
    mut director: ResMut<CutsceneDirector>,
    mut commands: Commands,
    cameras: Query<Entity, With<Camera2d>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut png_cache: Option<ResMut<PngAssetCache>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<ColorMaterial>>>,
    mut audio: Option<ResMut<Assets<AudioSource>>>,
) {
    for event in events.read() {
        if director.is_active() {
            debug!("cutscene {:?} ignored: another is playing", event.id);
            continue;
        }
        let Some((def, base_dir)) = library.get(&event.id) else {
            warn!("unknown cutscene {:?}", event.id);
            continue;
        };
        let sfx_handles = def
            .sfx
            .iter()
            .map(|cue| load_sfx(&base_dir.join(&cue.path), audio.as_deref_mut()))
            .collect();
        let overlay = cameras.iter().next().map(|camera| {
            let assets = RenderAssets {
                images: images.as_deref_mut(),
                png_cache: png_cache.as_deref_mut(),
                meshes: meshes.as_deref_mut(),
                materials: materials.as_deref_mut(),
            };
            spawn_overlay(&mut commands, camera, def, base_dir, assets)
        });
        director.active = Some(ActiveCutscene {
            id: event.id.clone(),
            def: def.clone(),
            base_dir: base_dir.to_path_buf(),
            elapsed: 0.0,
            sfx_handles,
            sfx_fired: vec![false; def.sfx.len()],
            overlay,
        });
    }
}

/// Loads a cue. A broken file is reported and stays silent.
fn load_sfx(path: &Path, audio: Option<&mut Assets<AudioSource>>) -> Option<Handle<AudioSource>> {
    let bytes = std::fs::read(path)
        .map_err(|err| err.to_string())
        .and_then(|bytes| validate_pcm_wav(&bytes).map(|()| bytes));
    match bytes {
        Ok(bytes) => Some(audio?.add(AudioSource {
            bytes: bytes.into(),
        })),
        Err(err) => {
            warn!("skipping cutscene sound {}: {err}", path.display());
            None
        }
    }
}

/// Spawns one element of the overlay as a child of `camera`.
fn spawn_part(
    commands: &mut Commands,
    camera: Entity,
    transform: Transform,
    bundle: impl Bundle,
) -> Entity {
    commands
        .spawn((
            CutsceneOverlay,
            ChildOf(camera),
            Visibility::default(),
            transform,
            bundle,
        ))
        .id()
}

/// Spawns the overlay under `camera`. Positions, sizes and animated values are
/// left to [`apply_overlay`].
fn spawn_overlay(
    commands: &mut Commands,
    camera: Entity,
    def: &CutsceneDef,
    base_dir: &Path,
    assets: RenderAssets,
) -> Overlay {
    let at = |z: f32| Transform::from_xyz(0.0, 0.0, z);
    let quad = |color: Color| Sprite::from_color(color, Vec2::ZERO);
    let text_at = |z: f32| at(z).with_scale(Vec3::new(TEXT_SCALE, TEXT_SCALE, 1.0));
    let text = |color: Color| {
        (
            Text2d::default(),
            TextFont {
                font_size: FontSize::Px(TEXT_FONT_SIZE),
                ..default()
            },
            TextColor(color),
            TextBounds::default(),
            Anchor::TOP_LEFT,
        )
    };
    let [r, g, b, a] = def.backdrop_color;

    let backdrop = (CutsceneBackdrop, quad(Color::srgba(r, g, b, a)));
    let backdrop = spawn_part(commands, camera, at(500.0), backdrop);
    let stage_root = spawn_part(commands, camera, at(505.0), CutsceneStageRoot);
    let top = (LetterboxTop, quad(Color::BLACK));
    let letterbox_top = spawn_part(commands, camera, at(570.0), top);
    let bottom = (LetterboxBottom, quad(Color::BLACK));
    let letterbox_bottom = spawn_part(commands, camera, at(571.0), bottom);
    let speaker = (DialogueSpeaker, text(Color::srgb(0.45, 0.9, 1.0)));
    let speaker = spawn_part(commands, camera, text_at(580.0), speaker);
    let body = (DialogueBody, text(Color::WHITE));
    let body = spawn_part(commands, camera, text_at(581.0), body);
    let fade = (BlackFade, quad(Color::BLACK));
    let fade = spawn_part(commands, camera, at(590.0), fade);

    Overlay {
        backdrop,
        stage_root,
        letterbox_top,
        letterbox_bottom,
        fade,
        speaker,
        body,
        items: spawn_stage(commands, stage_root, def, base_dir, assets),
    }
}

/// A primitive waiting for its place in the draw order.
struct Primitive<'a> {
    z: f32,
    layer: usize,
    /// The frame and shape of a polygon; `None` for a sprite.
    shape: Option<(usize, &'a VectorPolygon, Vec<[usize; 3]>)>,
}

/// Spawns every sprite and every polygon of every frame, each at its own `z`.
fn spawn_stage(
    commands: &mut Commands,
    root: Entity,
    def: &CutsceneDef,
    base_dir: &Path,
    mut assets: RenderAssets,
) -> Vec<StageItem> {
    let mut primitives = Vec::new();
    for (layer, content) in def.layers.iter().enumerate() {
        match content {
            CutsceneLayer::Sprite { z, .. } => primitives.push(Primitive {
                z: *z,
                layer,
                shape: None,
            }),
            CutsceneLayer::Vector { z, frames, .. } => {
                for (frame, content) in frames.iter().enumerate() {
                    for polygon in &content.polygons {
                        let Some(triangles) = triangulate_polygon(&polygon.points) else {
                            warn!("cutscene {:?}: skipping an invalid polygon", def.id);
                            continue;
                        };
                        primitives.push(Primitive {
                            z: *z,
                            layer,
                            shape: Some((frame, polygon, triangles)),
                        });
                    }
                }
            }
        }
    }
    // Stable, so equal `z` keeps the layer and primitive order.
    primitives.sort_by(|a, b| a.z.total_cmp(&b.z));
    if primitives.len() > MAX_STAGE_PRIMITIVES {
        warn!(
            "cutscene {:?}: drawing {MAX_STAGE_PRIMITIVES} of {} primitives",
            def.id,
            primitives.len()
        );
        primitives.truncate(MAX_STAGE_PRIMITIVES);
    }

    primitives
        .into_iter()
        .enumerate()
        .map(|(seq, primitive)| {
            let z = seq as f32 * STAGE_Z_STEP;
            let mut entity = commands.spawn((
                ChildOf(root),
                Visibility::default(),
                Transform::from_xyz(0.0, 0.0, z),
            ));
            let frame = match primitive.shape {
                Some((frame, polygon, triangles)) => {
                    if let (Some(meshes), Some(materials)) = (
                        assets.meshes.as_deref_mut(),
                        assets.materials.as_deref_mut(),
                    ) {
                        let [r, g, b, a] = polygon.color;
                        entity.insert((
                            Mesh2d(meshes.add(polygon_mesh(&polygon.points, &triangles))),
                            // Blending keeps every primitive in the `z`-sorted pass.
                            MeshMaterial2d(materials.add(ColorMaterial {
                                color: Color::srgba(r, g, b, a),
                                alpha_mode: AlphaMode2d::Blend,
                                ..default()
                            })),
                        ));
                    }
                    Some(frame)
                }
                None => {
                    if let CutsceneLayer::Sprite { image, size, .. } = &def.layers[primitive.layer]
                        && let (Some(images), Some(cache)) = (
                            assets.images.as_deref_mut(),
                            assets.png_cache.as_deref_mut(),
                        )
                    {
                        entity.insert(Sprite {
                            image: cache.load_png(&base_dir.join(image), images).handle,
                            custom_size: Some(*size),
                            ..default()
                        });
                    }
                    None
                }
            };
            StageItem {
                entity: entity.id(),
                layer: primitive.layer,
                frame,
            }
        })
        .collect()
}

fn polygon_mesh(points: &[Vec2], triangles: &[[usize; 3]]) -> Mesh {
    let positions: Vec<[f32; 3]> = points.iter().map(|p| [p.x, p.y, 0.0]).collect();
    let indices = triangles.iter().flatten().map(|&i| i as u32).collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

/// The overlay components that change during playback.
#[derive(SystemParam)]
pub struct OverlayParams<'w, 's> {
    transforms: Query<'w, 's, &'static mut Transform>,
    sprites: Query<'w, 's, &'static mut Sprite>,
    visibility: Query<'w, 's, &'static mut Visibility>,
    texts: Query<'w, 's, (&'static mut Text2d, &'static mut TextBounds)>,
}

/// Advances the playing cutscene, then finishes it or redraws its overlay.
#[allow(clippy::too_many_arguments)]
pub fn update_cutscene_director(
    time: Res<Time>,
    mut director: ResMut<CutsceneDirector>,
    mut input: ResMut<CutsceneInput>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    rig: Option<Res<CameraRig>>,
    mut commands: Commands,
    mut finished: MessageWriter<CutsceneFinishedEvent>,
    cameras: Query<(&Camera, Option<&Projection>), With<Camera2d>>,
    mut params: OverlayParams,
    overlays: Query<Entity, With<CutsceneOverlay>>,
    sounds: Query<Entity, With<CutsceneSfxEntity>>,
) {
    director.ended_this_frame = false;
    // Taken every frame, so a press never outlives it.
    let skip_requested = std::mem::take(&mut input.skip_just_pressed)
        || keys.is_some_and(|keys| {
            keys.any_just_pressed([KeyCode::Space, KeyCode::Enter, KeyCode::Escape])
        });
    let Some(active) = director.active.as_mut() else {
        return;
    };
    active.elapsed += time.delta_secs();

    let completed = active.elapsed >= active.def.duration;
    let skipped = !completed && skip_requested && active.elapsed >= active.def.skip_lock;
    if completed || skipped {
        for entity in overlays.iter().chain(sounds.iter()) {
            commands.entity(entity).try_despawn();
        }
        finished.write(CutsceneFinishedEvent {
            id: active.id.clone(),
            skipped,
        });
        director.active = None;
        director.ended_this_frame = true;
        return;
    }

    let cues = active.def.sfx.iter().zip(&active.sfx_handles);
    for ((cue, handle), fired) in cues.zip(&mut active.sfx_fired) {
        if *fired || active.elapsed < cue.t {
            continue;
        }
        *fired = true;
        if let Some(handle) = handle {
            commands.spawn((
                AudioPlayer::new(handle.clone()),
                PlaybackSettings::DESPAWN,
                CutsceneSfxEntity,
            ));
        }
    }

    if let Some(overlay) = &active.overlay
        && let Some((camera, projection)) = cameras.iter().next()
    {
        let fallback = rig.map_or_else(
            || CameraRig::default().fallback_viewport,
            |rig| rig.fallback_viewport,
        );
        let view = resolve_viewport_size(camera, projection, fallback);
        apply_overlay(&active.def, active.elapsed, overlay, view, &mut params);
    }
}

/// Lays the overlay out for a `view`-sized screen at time `elapsed`.
fn apply_overlay(
    def: &CutsceneDef,
    elapsed: f32,
    overlay: &Overlay,
    view: Vec2,
    params: &mut OverlayParams,
) {
    let half = view * 0.5;
    let bar = def.letterbox_height;

    for (entity, size, y) in [
        (overlay.backdrop, view, 0.0),
        (
            overlay.letterbox_top,
            Vec2::new(view.x, bar),
            half.y - bar * 0.5,
        ),
        (
            overlay.letterbox_bottom,
            Vec2::new(view.x, bar),
            bar * 0.5 - half.y,
        ),
        (overlay.fade, view, 0.0),
    ] {
        if let Ok(mut transform) = params.transforms.get_mut(entity) {
            transform.translation.y = y;
        }
        if let Ok(mut sprite) = params.sprites.get_mut(entity) {
            sprite.custom_size = Some(size);
        }
    }
    if let Ok(mut sprite) = params.sprites.get_mut(overlay.fade) {
        let alpha = sample_curve(&def.fade, elapsed).clamp(0.0, 1.0);
        sprite.color.set_alpha(alpha);
    }

    // XY only: scaling `z` would move the primitives out of their band.
    let zoom = sample_curve(&def.camera_zoom, elapsed);
    if let Ok(mut transform) = params.transforms.get_mut(overlay.stage_root) {
        transform.scale = Vec3::new(zoom, zoom, 1.0);
    }

    for item in &overlay.items {
        let (x, y) = match &def.layers[item.layer] {
            CutsceneLayer::Sprite { x, y, alpha, .. } => {
                if let Ok(mut sprite) = params.sprites.get_mut(item.entity) {
                    let alpha = sample_curve(alpha, elapsed).clamp(0.0, 1.0);
                    sprite.color.set_alpha(alpha);
                }
                (x, y)
            }
            CutsceneLayer::Vector { x, y, frames, .. } => {
                let current = frames.partition_point(|f| f.t <= elapsed).checked_sub(1);
                if let Ok(mut visibility) = params.visibility.get_mut(item.entity) {
                    visibility.set_if_neq(if current == item.frame {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                }
                (x, y)
            }
        };
        if let Ok(mut transform) = params.transforms.get_mut(item.entity) {
            transform.translation.x = sample_curve(x, elapsed);
            transform.translation.y = sample_curve(y, elapsed);
        }
    }

    let line = def
        .dialogue
        .iter()
        .find(|line| (line.start..line.end).contains(&elapsed));
    let speaker = line.map_or("", |line| &line.speaker);
    let speaker_top = bar - half.y - TEXT_MARGIN.y;
    let body_top = if speaker.is_empty() {
        speaker_top
    } else {
        speaker_top - SPEAKER_HEIGHT
    };
    let bounds = (Vec2::new(view.x - 2.0 * TEXT_MARGIN.x, bar - 2.0 * TEXT_MARGIN.y) / TEXT_SCALE)
        .max(Vec2::ZERO);
    for (entity, content, top) in [
        (overlay.speaker, speaker.to_owned(), speaker_top),
        (
            overlay.body,
            line.map_or_else(String::new, |line| typed_text(line, elapsed)),
            body_top,
        ),
    ] {
        if let Ok(mut transform) = params.transforms.get_mut(entity) {
            transform.translation.x = TEXT_MARGIN.x - half.x;
            transform.translation.y = top;
        }
        // Written only on change, to avoid laying the text out every frame.
        if let Ok((mut text, mut text_bounds)) = params.texts.get_mut(entity) {
            if text.0 != content {
                text.0 = content;
            }
            if text_bounds.width != Some(bounds.x) || text_bounds.height != Some(bounds.y) {
                *text_bounds = TextBounds::from(bounds);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use super::*;
    use bevy::audio::Decodable;
    use bevy::ecs::message::Messages;

    /// A binary fraction, so elapsed time stays exact in `f32`.
    const DT: f32 = 0.125;

    /// A per-test directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "platformer-core-cutscene-{}-{name}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, file: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(file);
            fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn def(json: &str) -> CutsceneDef {
        parse_cutscene_json(json).unwrap_or_else(|e| panic!("{json}: {e}"))
    }

    /// An app running only the director, with no render or audio resources.
    fn app(json: &str, base_dir: &Path) -> App {
        let mut app = App::new();
        let mut library = CutsceneLibrary::default();
        library.insert(def(json), base_dir.to_path_buf());
        app.insert_resource(library)
            .init_resource::<Time>()
            .init_resource::<CutsceneDirector>()
            .init_resource::<CutsceneInput>()
            .add_message::<PlayCutsceneEvent>()
            .add_message::<CutsceneFinishedEvent>()
            .add_systems(
                Update,
                (start_cutscene_director, update_cutscene_director).chain(),
            );
        app
    }

    /// Adds a camera and the render assets, so the overlay gets built.
    fn with_rendering(mut app: App) -> App {
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .init_resource::<PngAssetCache>();
        app.world_mut().spawn((Camera2d, Transform::default()));
        app
    }

    fn play(app: &mut App, id: &str) {
        app.world_mut()
            .write_message(PlayCutsceneEvent { id: id.to_owned() });
    }

    /// Runs one frame and returns the finished events it wrote.
    fn step(app: &mut App) -> Vec<(String, bool)> {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(DT));
        app.update();
        app.world_mut()
            .resource_mut::<Messages<CutsceneFinishedEvent>>()
            .drain()
            .map(|e| (e.id, e.skipped))
            .collect()
    }

    fn director(app: &App) -> &CutsceneDirector {
        app.world().resource::<CutsceneDirector>()
    }

    fn elapsed(app: &App) -> f32 {
        director(app).active.as_ref().expect("active").elapsed
    }

    fn press_skip(app: &mut App) {
        app.world_mut()
            .resource_mut::<CutsceneInput>()
            .skip_just_pressed = true;
    }

    fn skip_pending(app: &App) -> bool {
        app.world().resource::<CutsceneInput>().skip_just_pressed
    }

    fn count<C: Component>(app: &mut App) -> usize {
        app.world_mut().query::<&C>().iter(app.world()).count()
    }

    fn single<C: Component>(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<C>>()
            .single(app.world())
            .expect("exactly one entity")
    }

    fn get<C: Component>(app: &App, entity: Entity) -> &C {
        app.world().get::<C>(entity).expect("component")
    }

    /// Stage primitives in draw order.
    fn stage_items(app: &mut App) -> Vec<Entity> {
        let root = single::<CutsceneStageRoot>(app);
        let mut items: Vec<Entity> = get::<Children>(app, root).to_vec();
        items.sort_by(|a, b| {
            let z = |e: &Entity| get::<Transform>(app, *e).translation.z;
            z(a).total_cmp(&z(b))
        });
        items
    }

    fn material_color(app: &App, entity: Entity) -> Color {
        let handle = &get::<MeshMaterial2d<ColorMaterial>>(app, entity).0;
        app.world()
            .resource::<Assets<ColorMaterial>>()
            .get(handle)
            .expect("material")
            .color
    }

    // --- parsing -----------------------------------------------------------

    #[test]
    fn minimal_json_gets_the_documented_defaults() {
        let def = def(r#"{"id": "a", "duration": 2}"#);
        assert_eq!(def.id, "a");
        assert_eq!(def.duration, 2.0);
        assert_eq!(def.skip_lock, 0.45);
        assert_eq!(def.letterbox_height, 32.0);
        assert_eq!(def.backdrop_color, [0.0, 0.0, 0.0, 0.92]);
        assert_eq!(def.camera_zoom, [(0.0, 1.0)]);
        assert_eq!(def.fade, [(0.0, 0.0)]);
        assert!(def.layers.is_empty() && def.dialogue.is_empty() && def.sfx.is_empty());
    }

    #[test]
    fn parses_layers_dialogue_and_sfx() {
        let def = def(r#"{
            "id": "log", "duration": 3, "skip_lock": 0, "letterbox_height": 20,
            "backdrop_color": [0.1, 0.2, 0.3, 0.4],
            "camera_zoom": [[2, 1.5], [0, 1]],
            "fade": [[0, 1], [1, 0]],
            "layers": [
                {"type": "sprite", "image": "bg.png", "size": [64, 32]},
                {"type": "vector", "z": 2, "x": [[0, 5]], "frames": [
                    {"t": 1, "polygons": []},
                    {"t": 0, "polygons": [{"color": [1, 0, 0, 1], "points": [[0, 0], [1, 0], [0, 1]]}]},
                    {"t": 1, "polygons": [{"color": [0, 1, 0, 1], "points": [[0, 0], [2, 0], [0, 2]]}]}
                ]}
            ],
            "dialogue": [{"start": 0, "end": 1, "text": "PING"}],
            "sfx": [{"t": 0.5, "path": "../sfx/ping.wav"}]
        }"#);
        assert_eq!(def.skip_lock, 0.0);
        assert_eq!(def.letterbox_height, 20.0);
        assert_eq!(def.backdrop_color, [0.1, 0.2, 0.3, 0.4]);
        assert_eq!(def.camera_zoom, [(0.0, 1.0), (2.0, 1.5)]);
        assert_eq!(def.fade, [(0.0, 1.0), (1.0, 0.0)]);
        assert_eq!(
            def.layers[0],
            CutsceneLayer::Sprite {
                image: "bg.png".into(),
                size: Vec2::new(64.0, 32.0),
                z: 0.0,
                x: vec![(0.0, 0.0)],
                y: vec![(0.0, 0.0)],
                alpha: vec![(0.0, 1.0)],
            }
        );
        let CutsceneLayer::Vector { z, x, y, frames } = &def.layers[1] else {
            panic!("expected a vector layer");
        };
        assert_eq!(
            (*z, x.as_slice(), y.as_slice()),
            (2.0, &[(0.0, 5.0)][..], &[(0.0, 0.0)][..])
        );
        // Sorted by time; the later of two equal times wins.
        assert_eq!(frames.iter().map(|f| f.t).collect::<Vec<_>>(), [0.0, 1.0]);
        assert_eq!(frames[1].polygons[0].color, [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(frames[1].polygons[0].points[1], Vec2::new(2.0, 0.0));
        assert_eq!(
            def.dialogue,
            [DialogueLine {
                start: 0.0,
                end: 1.0,
                speaker: String::new(),
                text: "PING".to_owned(),
                chars_per_sec: 32.0,
            }]
        );
        assert_eq!(
            def.sfx,
            [SfxCue {
                t: 0.5,
                path: "../sfx/ping.wav".into()
            }]
        );
    }

    #[test]
    fn rejects_invalid_fields() {
        assert!(parse_cutscene_json(r#"{"id": "a", "duration": 1}"#).is_ok());
        for json in [
            "[]",
            r#"{"duration": 1}"#,
            r#"{"id": "", "duration": 1}"#,
            r#"{"id": 7, "duration": 1}"#,
            r#"{"id": "a"}"#,
            r#"{"id": "a", "duration": 0}"#,
            r#"{"id": "a", "duration": -1}"#,
            r#"{"id": "a", "duration": "1"}"#,
            r#"{"id": "a", "duration": 1e39}"#,
        ] {
            assert!(
                matches!(
                    parse_cutscene_json(json),
                    Err(CutsceneLoadError::InvalidField(_))
                ),
                "accepted {json}"
            );
        }
        let many = vec!["[0, 0]"; 513].join(",");
        for field in [
            r#""skip_lock": -1"#.to_owned(),
            r#""letterbox_height": null"#.to_owned(),
            r#""backdrop_color": [0, 0, 0]"#.to_owned(),
            r#""camera_zoom": []"#.to_owned(),
            r#""fade": [[0]]"#.to_owned(),
            r#""layers": {}"#.to_owned(),
            r#""layers": [1]"#.to_owned(),
            r#""layers": [{"type": "video"}]"#.to_owned(),
            r#""layers": [{"type": "sprite", "size": [1, 1]}]"#.to_owned(),
            r#""layers": [{"type": "sprite", "image": "a.png"}]"#.to_owned(),
            r#""layers": [{"type": "sprite", "image": "a.png", "size": [0, 1]}]"#.to_owned(),
            r#""layers": [{"type": "vector"}]"#.to_owned(),
            r#""layers": [{"type": "vector", "frames": []}]"#.to_owned(),
            r#""layers": [{"type": "vector", "frames": [{"t": 0}]}]"#.to_owned(),
            format!(
                r#""layers": [{{"type": "vector", "frames": [{{"t": 0, "polygons": [{{"color": [1, 1, 1, 1], "points": [{many}]}}]}}]}}]"#
            ),
            r#""dialogue": [{"start": 0, "end": 1}]"#.to_owned(),
            r#""dialogue": [{"start": 2, "end": 1, "text": "x"}]"#.to_owned(),
            r#""dialogue": [{"start": 0, "end": 1, "text": "x", "speaker": 3}]"#.to_owned(),
            r#""dialogue": [{"start": 0, "end": 1, "text": "x", "chars_per_sec": 0}]"#.to_owned(),
            r#""sfx": [{"t": 0}]"#.to_owned(),
            r#""sfx": [{"path": "a.wav"}]"#.to_owned(),
        ] {
            let json = format!(r#"{{"id": "a", "duration": 1, {field}}}"#);
            assert!(
                matches!(
                    parse_cutscene_json(&json),
                    Err(CutsceneLoadError::InvalidField(_))
                ),
                "accepted {field}"
            );
        }
    }

    #[test]
    fn reports_json_errors_with_their_position() {
        let err = parse_cutscene_json("{\n  \"id\": }").unwrap_err();
        assert!(
            matches!(&err, CutsceneLoadError::Json(e) if e.line == 2),
            "{err}"
        );
        assert!(err.to_string().contains("line 2"), "{err}");
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn loads_files_relative_to_their_directory() {
        let dir = TempDir::new("load");
        let path = dir.write("a.cutscene.json", br#"{"id": "a", "duration": 1}"#);
        let (loaded, base_dir) = load_cutscene_file(&path).unwrap();
        assert_eq!(loaded.id, "a");
        assert_eq!(base_dir, dir.0);

        let mut library = CutsceneLibrary::default();
        assert_eq!(library.load_file(&path), Ok("a".to_owned()));
        let (stored, stored_dir) = library.get("a").expect("stored");
        assert_eq!((stored, stored_dir), (&loaded, dir.0.as_path()));
        assert!(library.get("b").is_none());

        assert!(matches!(
            library.load_file(&dir.0.join("missing.json")),
            Err(CutsceneLoadError::Io(_))
        ));
        dir.write("a.cutscene.json", b"{");
        assert!(library.load_file(&path).is_err());
        assert!(library.get("a").is_some(), "a failed load keeps the entry");
    }

    // --- triangulation -----------------------------------------------------

    fn points(coords: &[(f32, f32)]) -> Vec<Vec2> {
        coords.iter().map(|&(x, y)| Vec2::new(x, y)).collect()
    }

    fn signed_area(p: &[Vec2]) -> f32 {
        (0..p.len())
            .map(|i| p[i].perp_dot(p[(i + 1) % p.len()]))
            .sum::<f32>()
            * 0.5
    }

    /// Every triangle is CCW and together they cover the polygon's area.
    fn assert_covers(coords: &[(f32, f32)]) {
        let polygon = points(coords);
        let triangles =
            triangulate_polygon(&polygon).unwrap_or_else(|| panic!("rejected {coords:?}"));
        let mut covered = 0.0;
        for triangle in &triangles {
            let area = signed_area(&triangle.map(|i| polygon[i]));
            assert!(area > 0.0, "{triangle:?} of {coords:?} is not CCW");
            covered += area;
        }
        assert_eq!(covered, signed_area(&polygon).abs(), "{coords:?}");
    }

    #[test]
    fn triangulates_convex_and_concave_polygons() {
        assert_covers(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        assert_covers(&[
            (0.0, 0.0),
            (4.0, 0.0),
            (6.0, 2.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (-2.0, 2.0),
        ]);
        // A comb: many reflex corners, so failed ear tests add up across
        // clips and only stay below the limit when each clip resets them.
        let mut comb = vec![(0.0, 0.0), (40.0, 0.0)];
        for tooth in (0..10).rev() {
            let x = tooth as f32 * 4.0;
            comb.extend([(x + 4.0, 10.0), (x + 2.0, 10.0), (x + 2.0, 2.0), (x, 2.0)]);
        }
        comb.pop();
        comb.push((0.0, 10.0));
        assert_covers(&comb);
    }

    #[test]
    fn triangulates_clockwise_polygons_with_input_indices() {
        let clockwise = [(0.0, 0.0), (0.0, 4.0), (2.0, 2.0), (4.0, 4.0), (4.0, 0.0)];
        assert!(signed_area(&points(&clockwise)) < 0.0);
        assert_covers(&clockwise);
    }

    #[test]
    fn triangulates_polygons_with_collinear_vertices() {
        assert_covers(&[(0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        assert_covers(&[(0.0, 0.0), (4.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
    }

    #[test]
    fn rejects_degenerate_polygons() {
        for coords in [
            &[][..],
            &[(0.0, 0.0)],
            &[(0.0, 0.0), (1.0, 0.0)],
            &[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 3.0)],
            &[(0.0, 0.0), (f32::NAN, 0.0), (0.0, 1.0)],
            &[(0.0, 0.0), (f32::MAX, 0.0), (0.0, f32::MAX)],
            // A symmetric bowtie cancels its own area.
            &[(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 4.0)],
        ] {
            assert_eq!(triangulate_polygon(&points(coords)), None, "{coords:?}");
        }
    }

    #[test]
    fn terminates_on_self_intersecting_polygons() {
        // No vertex of this loop is a valid ear.
        let tangled = points(&[
            (0.0, 0.0),
            (6.0, 6.0),
            (6.0, 0.0),
            (0.0, 6.0),
            (-1.0, 3.0),
            (7.0, 3.0),
        ]);
        assert_eq!(triangulate_polygon(&tangled), None);
    }

    // --- WAV ---------------------------------------------------------------

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = chunks.concat();
        let mut out = b"RIFF".to_vec();
        out.extend((body.len() as u32 + 4).to_le_bytes());
        out.extend(b"WAVE");
        out.extend(body);
        out
    }

    /// A `fmt ` body; fields are format, channels, rate, byte rate, block
    /// align and bits.
    fn fmt_body(
        format: u16,
        channels: u16,
        rate: u32,
        byte_rate: u32,
        align: u16,
        bits: u16,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(format.to_le_bytes());
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend(byte_rate.to_le_bytes());
        out.extend(align.to_le_bytes());
        out.extend(bits.to_le_bytes());
        out
    }

    /// A canonical `fmt ` body padded to `size` bytes.
    fn pcm(channels: u16, rate: u32, bits: u16, size: usize) -> Vec<u8> {
        let align = channels * (bits / 8);
        let mut body = fmt_body(1, channels, rate, rate * u32::from(align), align, bits);
        body.resize(size, 0);
        body
    }

    fn wav(channels: u16, bits: u16) -> Vec<u8> {
        riff(&[
            chunk(b"fmt ", &pcm(channels, 22_050, bits, 16)),
            chunk(b"data", &[0; 16]),
        ])
    }

    /// Runs the decoder that playback uses; it panics on a file hound rejects.
    fn decode(bytes: &[u8]) -> usize {
        let source = AudioSource {
            bytes: bytes.to_vec().into(),
        };
        let mut samples = 0;
        for _ in source.decoder().by_ref().take(1024) {
            samples += 1;
        }
        samples
    }

    #[test]
    fn accepts_pcm_wav_that_playback_can_decode() {
        for channels in [1, 2] {
            for bits in [8, 16] {
                let bytes = wav(channels, bits);
                assert_eq!(validate_pcm_wav(&bytes), Ok(()), "{channels}ch {bits}bit");
                assert_eq!(decode(&bytes), 16 / usize::from(bits / 8));
            }
        }
        let data = chunk(b"data", &[0; 4]);
        for bytes in [
            riff(&[chunk(b"fmt ", &pcm(1, 8_000, 16, 18)), data.clone()]),
            riff(&[chunk(b"fmt ", &pcm(2, 96_000, 16, 40)), data.clone()]),
            riff(&[
                chunk(b"LIST", &[0; 6]),
                chunk(b"fmt ", &pcm(1, 22_050, 16, 16)),
                chunk(b"fact", &[0; 4]),
                chunk(b"junk", &[0; 3]),
                data.clone(),
            ]),
        ] {
            assert_eq!(validate_pcm_wav(&bytes), Ok(()));
            assert_eq!(decode(&bytes), 2);
        }
    }

    #[test]
    fn rejects_wav_that_playback_cannot_decode() {
        let fmt = chunk(b"fmt ", &pcm(1, 22_050, 16, 16));
        let data = chunk(b"data", &[0; 4]);
        let with_fmt = |body: Vec<u8>| riff(&[chunk(b"fmt ", &body), data.clone()]);
        let mut wrong_magic = wav(1, 16);
        wrong_magic[0] = b'X';
        let mut wrong_tag = wav(1, 16);
        wrong_tag[8] = b'X';
        let mut truncated = wav(1, 16);
        truncated.pop();
        let mut huge_chunk = riff(&[chunk(b"junk", &[]), fmt.clone(), data.clone()]);
        huge_chunk[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        for (name, bytes) in [
            ("empty", Vec::new()),
            ("short header", b"RIFF\0\0\0\0WAV".to_vec()),
            ("no RIFF", wrong_magic),
            ("no WAVE", wrong_tag),
            ("fmt size 14", with_fmt(pcm(1, 22_050, 16, 14))),
            ("fmt size 17", with_fmt(pcm(1, 22_050, 16, 17))),
            (
                "float format",
                with_fmt(fmt_body(3, 1, 22_050, 44_100, 2, 16)),
            ),
            ("no channels", with_fmt(fmt_body(1, 0, 22_050, 0, 0, 16))),
            (
                "3 channels",
                with_fmt(fmt_body(1, 3, 22_050, 132_300, 6, 16)),
            ),
            ("slow rate", with_fmt(pcm(1, 7_999, 16, 16))),
            ("fast rate", with_fmt(pcm(1, 96_001, 16, 16))),
            ("24 bit", with_fmt(pcm(1, 22_050, 24, 16))),
            ("12 bit", with_fmt(fmt_body(1, 1, 22_050, 22_050, 1, 12))),
            (
                "block align",
                with_fmt(fmt_body(1, 1, 22_050, 88_200, 4, 16)),
            ),
            ("byte rate", with_fmt(fmt_body(1, 1, 22_050, 44_101, 2, 16))),
            ("short fmt", riff(&[chunk(b"fmt ", &[1, 0])])),
            ("data first", riff(&[data.clone(), fmt.clone()])),
            ("no data", riff(std::slice::from_ref(&fmt))),
            ("empty data", riff(&[fmt.clone(), chunk(b"data", &[])])),
            ("truncated data", truncated),
            (
                "half frame",
                riff(&[
                    chunk(b"fmt ", &pcm(2, 22_050, 16, 16)),
                    chunk(b"data", &[0; 6]),
                ]),
            ),
            (
                "fact size",
                riff(&[fmt.clone(), chunk(b"fact", &[0; 8]), data.clone()]),
            ),
            ("huge chunk", huge_chunk),
            (
                // hound skips no pad byte after an odd chunk, so it loses its place.
                "padded odd chunk",
                riff(&[
                    fmt.clone(),
                    [chunk(b"junk", &[0; 3]), vec![0]].concat(),
                    data.clone(),
                ]),
            ),
        ] {
            assert!(validate_pcm_wav(&bytes).is_err(), "accepted {name}");
        }
    }

    #[test]
    fn whatever_it_accepts_decodes_without_panicking() {
        let base = riff(&[
            chunk(b"fmt ", &pcm(2, 22_050, 16, 18)),
            chunk(b"fact", &[2, 0, 0, 0]),
            chunk(b"data", &[0; 8]),
        ]);
        assert_eq!(validate_pcm_wav(&base), Ok(()));
        let mut variants: Vec<Vec<u8>> = (0..base.len()).map(|len| base[..len].to_vec()).collect();
        for i in 0..base.len() {
            for value in [
                0,
                1,
                2,
                4,
                8,
                16,
                18,
                40,
                0x7f,
                0xff,
                base[i].wrapping_add(1),
            ] {
                let mut mutated = base.clone();
                mutated[i] = value;
                variants.push(mutated);
            }
        }
        for bytes in variants {
            if validate_pcm_wav(&bytes).is_ok() {
                decode(&bytes);
            }
        }
    }

    // --- director ----------------------------------------------------------

    const SHORT: &str = r#"{"id": "short", "duration": 0.5, "skip_lock": 0.25}"#;
    const LONG: &str = r#"{"id": "long", "duration": 10}"#;

    #[test]
    fn plays_to_the_end_without_camera_or_assets() {
        let mut app = app(SHORT, Path::new(""));
        assert!(step(&mut app).is_empty());
        assert!(!director(&app).is_active());

        play(&mut app, "short");
        for frame in 1..4 {
            assert!(step(&mut app).is_empty());
            assert!(director(&app).is_active());
            assert_eq!(elapsed(&app), frame as f32 * DT);
        }
        assert_eq!(step(&mut app), [("short".to_owned(), false)]);
        assert!(!director(&app).is_active());
        assert!(director(&app).ended_this_frame);
        assert!(step(&mut app).is_empty());
        assert!(!director(&app).ended_this_frame);
        assert_eq!(count::<CutsceneOverlay>(&mut app), 0);
    }

    #[test]
    fn skip_is_ignored_and_dropped_inside_the_lock_window() {
        let mut app = app(LONG, Path::new(""));
        play(&mut app, "long");
        // 0.125, 0.25 and 0.375 are inside the default 0.45 s lock.
        for _ in 0..3 {
            press_skip(&mut app);
            assert!(step(&mut app).is_empty());
            assert!(!skip_pending(&app), "cleared every frame");
        }
        assert!(step(&mut app).is_empty(), "an early press must not linger");
        press_skip(&mut app);
        assert_eq!(step(&mut app), [("long".to_owned(), true)]);
        assert!(director(&app).ended_this_frame);
        assert!(!skip_pending(&app));

        press_skip(&mut app);
        step(&mut app);
        assert!(!skip_pending(&app), "cleared while idle too");
    }

    #[test]
    fn space_enter_and_escape_skip() {
        for (key, skips) in [
            (KeyCode::Space, true),
            (KeyCode::Enter, true),
            (KeyCode::Escape, true),
            (KeyCode::KeyE, false),
        ] {
            let mut app = app(LONG, Path::new(""));
            app.init_resource::<ButtonInput<KeyCode>>();
            play(&mut app, "long");
            for _ in 0..4 {
                step(&mut app);
            }
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
            assert_eq!(!step(&mut app).is_empty(), skips, "{key:?}");
        }
    }

    #[test]
    fn ignores_duplicate_and_unknown_plays() {
        let mut app = app(SHORT, Path::new(""));
        play(&mut app, "nope");
        step(&mut app);
        assert!(!director(&app).is_active());

        play(&mut app, "short");
        play(&mut app, "short");
        step(&mut app);
        step(&mut app);
        play(&mut app, "short");
        step(&mut app);
        assert_eq!(elapsed(&app), 3.0 * DT, "not restarted");
        assert_eq!(step(&mut app).len(), 1);
        assert!(step(&mut app).is_empty());
        assert!(!director(&app).is_active());

        play(&mut app, "short");
        step(&mut app);
        assert_eq!(elapsed(&app), DT, "replays once finished");
    }

    #[test]
    fn a_library_change_does_not_touch_the_active_clip() {
        let mut app = app(SHORT, Path::new(""));
        play(&mut app, "short");
        step(&mut app);
        app.world_mut()
            .resource_mut::<CutsceneLibrary>()
            .insert(def(r#"{"id": "short", "duration": 9}"#), PathBuf::new());
        assert_eq!(director(&app).active.as_ref().unwrap().def.duration, 0.5);
        for _ in 0..2 {
            step(&mut app);
        }
        assert_eq!(step(&mut app).len(), 1);

        play(&mut app, "short");
        step(&mut app);
        assert_eq!(director(&app).active.as_ref().unwrap().def.duration, 9.0);
    }

    const WITH_SFX: &str = r#"{"id": "s", "duration": 2, "sfx": [
        {"t": 0.25, "path": "beep.wav"},
        {"t": 0, "path": "missing.wav"},
        {"t": 0, "path": "broken.wav"},
        {"t": 2, "path": "beep.wav"}
    ]}"#;

    #[test]
    fn fires_each_sfx_cue_once_and_skips_bad_files() {
        let dir = TempDir::new("sfx");
        dir.write("beep.wav", &wav(1, 16));
        dir.write("broken.wav", b"RIFF");
        let mut app = app(WITH_SFX, &dir.0);
        app.init_resource::<Assets<AudioSource>>();
        play(&mut app, "s");
        step(&mut app);
        let active = director(&app).active.as_ref().unwrap();
        let loaded: Vec<bool> = active.sfx_handles.iter().map(Option::is_some).collect();
        assert_eq!(loaded, [true, false, false, true]);
        assert_eq!(count::<CutsceneSfxEntity>(&mut app), 0);

        step(&mut app);
        step(&mut app);
        assert_eq!(count::<CutsceneSfxEntity>(&mut app), 1);
        let entity = single::<CutsceneSfxEntity>(&mut app);
        assert!(app.world().get::<AudioPlayer>(entity).is_some());
        assert!(matches!(
            get::<PlaybackSettings>(&app, entity).mode,
            bevy::audio::PlaybackMode::Despawn
        ));

        press_skip(&mut app);
        step(&mut app);
        step(&mut app);
        assert!(!director(&app).is_active());
        assert_eq!(count::<CutsceneSfxEntity>(&mut app), 0);
    }

    #[test]
    fn starts_no_sound_on_the_finishing_frame() {
        let dir = TempDir::new("late-sfx");
        dir.write("beep.wav", &wav(1, 16));
        let json = r#"{"id": "s", "duration": 0.25, "sfx": [{"t": 0.25, "path": "beep.wav"}]}"#;
        let mut app = app(json, &dir.0);
        app.init_resource::<Assets<AudioSource>>();
        play(&mut app, "s");
        step(&mut app);
        assert_eq!(step(&mut app).len(), 1);
        step(&mut app);
        assert_eq!(count::<CutsceneSfxEntity>(&mut app), 0);
    }

    const STAGE: &str = r#"{
        "id": "stage", "duration": 4, "skip_lock": 0, "letterbox_height": 32,
        "camera_zoom": [[0, 1], [1, 2]],
        "fade": [[0, 1], [0.5, 0]],
        "layers": [
            {"type": "vector", "x": [[0, 0], [1, 8]], "y": [[0, 3]], "frames": [
                {"t": 0.25, "polygons": [
                    {"color": [1, 0, 0, 1], "points": [[0, 0], [4, 0], [0, 4]]},
                    {"color": [1, 0, 0, 1], "points": [[0, 0], [1, 1]]},
                    {"color": [0, 0, 1, 1], "points": [[0, 0], [4, 0], [0, 4]]}
                ]},
                {"t": 0.5, "polygons": [{"color": [1, 1, 0, 1], "points": [[0, 0], [4, 0], [0, 4]]}]}
            ]},
            {"type": "vector", "frames": [
                {"t": 0, "polygons": [{"color": [0, 1, 0, 1], "points": [[0, 0], [4, 0], [0, 4]]}]}
            ]},
            {"type": "sprite", "image": "bg.png", "size": [64, 32], "z": -1,
             "y": [[0, 4]], "alpha": [[0, 0], [1, 1]]}
        ],
        "dialogue": [{"start": 0.25, "end": 1, "speaker": "БАЗА", "text": "Приём, связь есть.", "chars_per_sec": 16}]
    }"#;

    fn stage_app() -> App {
        let mut app = with_rendering(app(STAGE, Path::new("no-such-dir")));
        play(&mut app, "stage");
        step(&mut app);
        app
    }

    #[test]
    fn stacks_stage_primitives_in_strictly_increasing_z() {
        let mut app = stage_app();
        let items = stage_items(&mut app);
        // The sprite has the lowest layer `z`; equal ones keep file order, and
        // the 2-point polygon takes no slot.
        assert_eq!(items.len(), 5);
        assert!(app.world().get::<Sprite>(items[0]).is_some());
        let colors: Vec<Color> = items[1..]
            .iter()
            .map(|&e| material_color(&app, e))
            .collect();
        assert_eq!(
            colors,
            [
                Color::srgba(1.0, 0.0, 0.0, 1.0),
                Color::srgba(0.0, 0.0, 1.0, 1.0),
                Color::srgba(1.0, 1.0, 0.0, 1.0),
                Color::srgba(0.0, 1.0, 0.0, 1.0),
            ]
        );
        for (seq, &item) in items.iter().enumerate() {
            assert_eq!(
                get::<Transform>(&app, item).translation.z,
                seq as f32 * 0.01
            );
        }
        let mesh = &get::<Mesh2d>(&app, items[1]).0;
        let mesh = app.world().resource::<Assets<Mesh>>().get(mesh).unwrap();
        assert_eq!(mesh.count_vertices(), 3);
        assert_eq!(mesh.indices().map(|i| i.len()), Some(3));
    }

    #[test]
    fn caps_the_number_of_stage_primitives() {
        let triangle = r#"{"color": [1, 1, 1, 1], "points": [[0, 0], [1, 0], [0, 1]]}"#;
        let json = format!(
            r#"{{"id": "many", "duration": 1, "layers": [{{"type": "vector", "frames": [
                {{"t": 0, "polygons": [{}]}}]}}]}}"#,
            vec![triangle; 5_010].join(",")
        );
        let mut app = with_rendering(app(&json, Path::new("")));
        play(&mut app, "many");
        step(&mut app);
        let items = stage_items(&mut app);
        assert_eq!(items.len(), 4_999);
        let top = get::<Transform>(&app, *items.last().unwrap()).translation.z;
        assert!(505.0 + top < 555.0);
    }

    #[test]
    fn builds_a_screen_locked_overlay() {
        let mut app = stage_app();
        let camera = single::<Camera2d>(&mut app);
        let parts = [
            (single::<CutsceneBackdrop>(&mut app), 500.0),
            (single::<CutsceneStageRoot>(&mut app), 505.0),
            (single::<LetterboxTop>(&mut app), 570.0),
            (single::<LetterboxBottom>(&mut app), 571.0),
            (single::<DialogueSpeaker>(&mut app), 580.0),
            (single::<DialogueBody>(&mut app), 581.0),
            (single::<BlackFade>(&mut app), 590.0),
        ];
        for (entity, z) in parts {
            assert_eq!(get::<ChildOf>(&app, entity).parent(), camera);
            assert_eq!(get::<Transform>(&app, entity).translation.z, z);
        }
        let [backdrop, _, top, bottom, speaker, body, fade] = parts.map(|(entity, _)| entity);
        let size = |app: &App, e| get::<Sprite>(app, e).custom_size.unwrap();
        // The camera has no viewport yet, so the 320x192 fallback applies.
        assert_eq!(size(&app, backdrop), Vec2::new(320.0, 192.0));
        assert_eq!(size(&app, fade), Vec2::new(320.0, 192.0));
        assert_eq!(size(&app, top), Vec2::new(320.0, 32.0));
        assert_eq!(get::<Transform>(&app, top).translation.y, 80.0);
        assert_eq!(get::<Transform>(&app, bottom).translation.y, -80.0);
        for text in [speaker, body] {
            assert_eq!(
                get::<Transform>(&app, text).scale,
                Vec3::new(0.25, 0.25, 1.0)
            );
            assert_eq!(get::<TextFont>(&app, text).font_size, FontSize::Px(32.0));
            assert_eq!(*get::<Anchor>(&app, text), Anchor::TOP_LEFT);
            let bounds = get::<TextBounds>(&app, text);
            assert_eq!((bounds.width, bounds.height), (Some(1200.0), Some(104.0)));
        }
    }

    #[test]
    fn animates_zoom_fade_layers_and_dialogue() {
        let mut app = stage_app();
        let root = single::<CutsceneStageRoot>(&mut app);
        let fade = single::<BlackFade>(&mut app);
        let speaker = single::<DialogueSpeaker>(&mut app);
        let body = single::<DialogueBody>(&mut app);
        let items = stage_items(&mut app);
        let [sprite, red, _, yellow, green] = items[..] else {
            panic!("expected five primitives");
        };
        let shown = |app: &App| {
            [red, yellow, green].map(|e| *get::<Visibility>(app, e) != Visibility::Hidden)
        };
        let text = |app: &App, e| get::<Text2d>(app, e).0.clone();

        // t = 0.125: before the first red frame and the dialogue line.
        assert_eq!(
            get::<Transform>(&app, root).scale,
            Vec3::new(1.125, 1.125, 1.0)
        );
        assert_eq!(get::<Sprite>(&app, fade).color.alpha(), 0.75);
        assert_eq!(shown(&app), [false, false, true]);
        assert_eq!(text(&app, body), "");
        assert_eq!(get::<Sprite>(&app, sprite).color.alpha(), 0.125);
        assert_eq!(
            get::<Transform>(&app, sprite).translation.xy(),
            Vec2::new(0.0, 4.0)
        );
        assert_eq!(
            get::<Transform>(&app, red).translation.xy(),
            Vec2::new(1.0, 3.0)
        );

        step(&mut app); // t = 0.25
        assert_eq!(shown(&app), [true, false, true]);
        assert_eq!(text(&app, speaker), "БАЗА");
        assert_eq!(text(&app, body), "");

        step(&mut app); // t = 0.375: two characters typed.
        assert_eq!(text(&app, body), "Пр");

        step(&mut app); // t = 0.5: the second frame replaces the first.
        assert_eq!(shown(&app), [false, true, true]);
        assert_eq!(text(&app, body), "Приё");
        assert_eq!(get::<Sprite>(&app, fade).color.alpha(), 0.0);
        assert_eq!(get::<Transform>(&app, root).scale, Vec3::new(1.5, 1.5, 1.0));

        for _ in 0..4 {
            step(&mut app);
        }
        assert_eq!(text(&app, speaker), "", "t = 1.0: the line has ended");
        assert_eq!(text(&app, body), "");
    }

    #[test]
    fn skipping_removes_the_whole_overlay() {
        let mut app = stage_app();
        let items = stage_items(&mut app);
        press_skip(&mut app);
        assert_eq!(step(&mut app).len(), 1);
        assert_eq!(count::<CutsceneOverlay>(&mut app), 0);
        assert_eq!(count::<CutsceneStageRoot>(&mut app), 0);
        for item in items {
            assert!(app.world().get_entity(item).is_err());
        }
    }

    #[test]
    fn types_whole_characters() {
        let line = DialogueLine {
            start: 1.0,
            end: 9.0,
            speaker: String::new(),
            text: "né 😀!".to_owned(),
            chars_per_sec: 2.0,
        };
        for (t, expected) in [
            (0.0, ""),
            (1.0, ""),
            (2.0, "né"),
            (3.0, "né 😀"),
            (8.0, "né 😀!"),
            (f32::MAX, "né 😀!"),
        ] {
            assert_eq!(typed_text(&line, t), expected, "at {t}");
        }
    }
}
