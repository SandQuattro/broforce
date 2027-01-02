//! Minimal local asset access for the rewrite.
//!
//! Original Broforce assets are extracted once from `/Applications/Broforce.app`
//! into the git-ignored `assets/local/` directory by the scripts in `scripts/`.
//! Raw sprites are stored as `BRGA`: 4-byte magic, little-endian u32 width,
//! little-endian u32 height, then top-down RGBA8 pixels.

#[allow(clippy::approx_constant)]
pub mod boss_cutscenes;
#[allow(dead_code)]
pub mod bro_audio;
#[allow(dead_code)]
pub mod bro_defs;
#[allow(dead_code)]
pub mod bro_intros;
pub mod credits_data;
pub mod decor_prefabs;
pub mod gib_prefabs;
pub mod hanging_prefabs;
#[allow(dead_code)]
pub mod level1_prefabs;
pub mod terrain_compat;
pub mod terrain_mask;
pub mod terrain_prefabs;
pub mod terrain_sets;
pub mod vfs;
#[allow(clippy::approx_constant)]
pub mod world_map;

use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use platformer_core::remote_assets::AssetSpec;

use level1_prefabs::PieceDef;

use crate::level::{BiomeTheme, LevelData, Territory};
use crate::parallax::CAVES;
use crate::weather::Sky;

pub const BRGA_MAGIC: &[u8; 4] = b"BRGA";

/// Maps Broforce's `HeroType` enum integer (`HeroType.cs`, used by campaign
/// `forcedBros` and World Map `RequiredHeroType`) to our internal `BROS` ID
/// (`0..48` in `src/assets/bro_defs.rs`).
pub const fn hero_type_to_bro_id(hero_type: i32) -> Option<usize> {
    match hero_type {
        0 => Some(0),   // Rambro
        1 => Some(1),   // Brommando
        2 => Some(2),   // BaBroracus -> Broracus
        3 => Some(3),   // BrodellWalker -> Brodell
        4 => Some(6),   // Blade -> Brade
        5 => Some(5),   // McBrover -> MacBrover
        6 => Some(8),   // Brononymous -> BroInBlack
        7 => Some(11),  // Brobocop
        8 => Some(7),   // BroDredd
        9 => Some(4),   // BroHard
        10 => Some(23), // MadMaxBrotansky -> BroMax
        11 => Some(9),  // SnakeBroSkin -> Snake
        12 => Some(10), // Brominator
        13 => Some(12), // IndianaBrones -> Indiana
        14 => Some(13), // AshBrolliams -> Ash
        15 => Some(14), // Nebro -> Anderbro
        16 => Some(15), // BoondockBros -> Boondock
        17 => Some(16), // Brochete
        18 => Some(17), // BronanTheBrobarian -> Bronan
        19 => Some(18), // EllenRipbro -> Ripbro
        20 => Some(22), // CherryBroling -> Cherry
        21 => Some(19), // TimeBroVanDamme -> TimeBro
        22 => Some(21), // ColJamesBroddock -> Broddock
        23 => Some(20), // BroniversalSoldier -> Broniversal
        24 => Some(41), // BroneyRoss
        25 => Some(42), // LeeBroxmas
        26 => Some(43), // BronnarJensen
        27 => Some(44), // HaleTheBro -> BroCaesar
        28 => Some(47), // TrentBroser
        29 => Some(45), // Broc -> BroctorDeath
        30 => Some(46), // TollBroad
        31 => Some(24), // TheBrode
        32 => Some(23), // BroMax
        33 => Some(25), // DoubleBroSeven
        34 => Some(26), // Predabro -> Brodator
        35 => Some(29), // TheBrofessional -> Brofessional
        36 => Some(38), // BrondleFly -> SethBrondle
        37 => Some(28), // BroveHeart -> Broheart
        38 => Some(27), // TheBrocketeer -> Brocketeer
        39 => Some(33), // TankBro
        40 => Some(30), // Broden
        41 => Some(31), // TheBrolander -> Brolander
        42 => Some(34), // BroLee
        43 => Some(32), // DirtyHarry -> DirtyBrory
        45 => Some(35), // Xebro
        47 => Some(39), // Broffy
        48 => Some(40), // Desperabro
        49 => Some(37), // BroGummer -> BurtBrommer
        51 => Some(36), // DemolitionBro
        _ => None,
    }
}

/// System set on `OnEnter(AssetState::Ready)` for plugins that load sprite/LUT/noise
/// art from [`local_assets_dir`] before world setup spawns entities.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LoadGameArt;

static ASSET_ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);
static LOCAL_AUDIO_SOURCE: AtomicBool = AtomicBool::new(false);

/// Sets the resolved asset directory used by [`local_assets_dir`].
/// Invoked by [`platformer_core::remote_assets::AssetBootstrapPlugin::on_ready`].
pub fn set_asset_root(root: &Path) {
    if let Ok(mut guard) = ASSET_ROOT.write() {
        *guard = Some(root.to_path_buf());
    }
}

/// Records that the `"local://"` Bevy asset source has been registered on the app.
pub(crate) fn mark_local_audio_source_registered() {
    LOCAL_AUDIO_SOURCE.store(true, Ordering::Relaxed);
}

/// Asset discovery & remote download specification for Broforce (shared with
/// `platformer_core::remote_assets::AssetBootstrapPlugin`).
pub fn asset_spec() -> AssetSpec {
    AssetSpec {
        app_name: env!("CARGO_PKG_NAME").into(),
        display_name: "Broforce".into(),
        env_prefix: "BROFORCE".into(),
        local_rel: PathBuf::from("assets/local"),
        bundle_subdir: "broforce".into(),
        manifest_dir: Some(PathBuf::from(env!("CARGO_MANIFEST_DIR"))),
        sentinel: PathBuf::from("levels/level1a.full"),
        optional_packs: Vec::new(),
    }
}

/// Resolves the directory containing `shaders/` for Bevy's default `AssetPlugin`.
pub(crate) fn shaders_assets_dir() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        "assets".into()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            candidates.push(exe_dir.join("../Resources/assets"));
            candidates.push(exe_dir.join("assets"));
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("assets"));
        }
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));

        for dir in candidates {
            if dir.join("shaders").is_dir() {
                return std::fs::canonicalize(&dir)
                    .unwrap_or(dir)
                    .to_string_lossy()
                    .into_owned();
            }
        }
        "assets".into()
    }
}

/// Loads an audio clip relative to the resolved asset root (`local_assets_dir()`).
///
/// Uses the `"local://"` Bevy asset source registered at startup (which points to
/// either the local extracted assets or the user cache populated by
/// `AssetBootstrapPlugin`), falling back to `"local/<rel>"` in headless unit tests.
/// On `wasm32`, `.wav` paths are rewritten to `.ogg` for 10x smaller web audio streaming.
pub fn load_local_audio(server: &AssetServer, rel: &str) -> Handle<AudioSource> {
    let trimmed = rel.strip_prefix("local/").unwrap_or(rel);
    #[cfg(target_arch = "wasm32")]
    let owned: String = if let Some(stem) = trimmed.strip_suffix(".wav") {
        format!("{stem}.ogg")
    } else {
        trimmed.to_owned()
    };
    #[cfg(target_arch = "wasm32")]
    let trimmed = owned.as_str();
    if LOCAL_AUDIO_SOURCE.load(Ordering::Relaxed) {
        server.load(format!("local://{trimmed}"))
    } else {
        server.load(format!("local/{trimmed}"))
    }
}

pub fn local_assets_dir() -> PathBuf {
    #[cfg(target_arch = "wasm32")]
    {
        PathBuf::from("vfs")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(root) = ASSET_ROOT.read().ok().and_then(|guard| guard.clone()) {
            return root;
        }
        let cwd_dir = PathBuf::from("assets/local");
        if cwd_dir.exists() {
            return cwd_dir;
        }
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/local")
    }
}

/// The pixels of a picture, and the name that it has in every copy of the game.
pub struct Pixels {
    bytes: Vec<u8>,
    name: Option<&'static str>,
}

impl From<Vec<u8>> for Pixels {
    fn from(bytes: Vec<u8>) -> Self {
        Self { bytes, name: None }
    }
}

impl std::ops::Deref for Pixels {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes
    }
}

/// Keeps one copy of every name for good: there are no more of them than files.
fn keep_name(name: String) -> &'static str {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().unwrap();
    if let Some(known) = names.get(name.as_str()) {
        return known;
    }
    let name = name.leak();
    names.insert(name);
    name
}

/// The name of a picture of one colour.
fn plain_name(w: u32, h: u32, pixels: &[u8]) -> Option<String> {
    let (color, rest) = pixels.split_first_chunk::<4>()?;
    let is_plain = rest.as_chunks::<4>().0.iter().all(|pixel| pixel == color);
    is_plain.then(|| format!("#{w}x{h}:{:08x}", u32::from_be_bytes(*color)))
}

/// The picture that has this name in another copy of the game.
pub fn picture_by_name(name: &str, linear: bool) -> Option<Image> {
    /// Of a picture of one colour: more than any of the game has.
    const MAX_SIDE: u32 = 4096;
    let Some(plain) = name.strip_prefix('#') else {
        let name = Path::new(name);
        let is_inside = name
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        let path = is_inside.then(|| local_assets_dir().join(name))?;
        let (w, h, pixels) = read_rgba_file(&path).ok()?;
        return Some(rgba_to_image(w, h, pixels, linear));
    };
    let (size, color) = plain.split_once(':')?;
    let (w, h) = size.split_once('x')?;
    let side = |text: &str| {
        text.parse()
            .ok()
            .filter(|side| (1..=MAX_SIDE).contains(side))
    };
    let (w, h): (u32, u32) = (side(w)?, side(h)?);
    let color = u32::from_str_radix(color, 16).ok()?.to_be_bytes();
    let pixels = color.repeat((w * h) as usize);
    Some(rgba_to_image(w, h, pixels, linear))
}

/// Reads a `BRGA` file into `(width, height, rgba_pixels)`.
pub fn read_rgba_file(path: &Path) -> Result<(u32, u32, Pixels), String> {
    let bytes = vfs::read_bytes(path)?;
    if bytes.len() < 12 || &bytes[..4] != BRGA_MAGIC {
        return Err(format!("{} is not a BRGA file", path.display()));
    }
    let w = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let h = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let expected = 12 + (w as usize) * (h as usize) * 4;
    if w == 0 || h == 0 || bytes.len() != expected {
        return Err(format!(
            "{}: bad BRGA dimensions {w}x{h} for {} bytes",
            path.display(),
            bytes.len()
        ));
    }
    let inside = path.strip_prefix(local_assets_dir()).unwrap_or(path);
    let parts: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
    let pixels = Pixels {
        bytes: bytes[12..].to_vec(),
        name: Some(keep_name(parts.join("/"))),
    };
    Ok((w, h, pixels))
}

pub fn rgba_to_image(w: u32, h: u32, pixels: impl Into<Pixels>, linear: bool) -> Image {
    let Pixels { bytes, name } = pixels.into();
    let name = name.or_else(|| plain_name(w, h, &bytes).map(keep_name));
    let mut img = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.label = name;
    img.sampler = if linear {
        ImageSampler::linear()
    } else {
        ImageSampler::nearest()
    };
    img
}

pub(crate) fn load_image(root: &Path, rel: &str, linear: bool) -> Image {
    let path = root.join(rel);
    match read_rgba_file(&path) {
        Ok((w, h, pixels)) => rgba_to_image(w, h, pixels, linear),
        Err(err) => {
            error!(%err);
            // Visible magenta fallback so missing extraction is obvious.
            rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false)
        }
    }
}

/// One composed prefab sprite loaded into an image handle.
#[derive(Clone)]
pub struct L1Piece {
    pub image: Handle<Image>,
    /// Sprite centre relative to the prefab placement origin, in world pixels.
    pub center: Vec2,
    /// Drawn size in world pixels (already includes prefab scale).
    pub size: Vec2,
    /// `ParallaxFollow` factors from the prefab; `(0, 0)` means static.
    pub parallax: Vec2,
    /// `ParallaxWeatherShifter`: the pictures under the later skies of the level.
    pub later: Vec<(Sky, Handle<Image>)>,
    /// `LightningObject.lighntingTexture`.
    pub lit: Option<Handle<Image>>,
}

fn load_piece(root: &Path, def: PieceDef, images: &mut Assets<Image>, linear: bool) -> L1Piece {
    place(def, images.add(load_image(root, def.file, linear)))
}

/// A tree in front with its look for the only sky that changes above such ones.
fn load_tree(root: &Path, def: PieceDef, images: &mut Assets<Image>) -> L1Piece {
    let mut tree = load_piece(root, def, images, false);
    let file = def.file.replace("env/l1", "weather/jungle/overcast");
    if vfs::exists(&root.join(&file)) {
        let picture = images.add(load_image(root, &file, false));
        tree.later.push((Sky::Overcast, picture));
    }
    tree
}

fn place(def: PieceDef, image: Handle<Image>) -> L1Piece {
    L1Piece {
        image,
        center: Vec2::new(
            def.offset_x + def.width * 0.5,
            def.offset_y + def.height * 0.5,
        ),
        size: Vec2::new(def.width, def.height),
        parallax: Vec2::new(def.parallax_x, def.parallax_y),
        later: vec![],
        lit: None,
    }
}

/// Loads the backdrops of one level in the looks of its skies.
struct Backdrops<'a> {
    root: &'a Path,
    images: &'a mut Assets<Image>,
    theme: BiomeTheme,
    first: Option<Sky>,
    later: Vec<Sky>,
}

impl Backdrops<'_> {
    /// `file` in another look, `None` if it stays as it is.
    fn in_look(&mut self, file: &str, look: &str) -> Option<Handle<Image>> {
        let name = file.rsplit('/').next()?;
        let file = format!("weather/{}/{look}/{name}", self.theme.slug());
        let exists = vfs::exists(&self.root.join(&file));
        exists.then(|| self.load(&file))
    }

    fn load(&mut self, file: &str) -> Handle<Image> {
        // Only the sky and the fog of Hell/Desert are smooth.
        let is_fog =
            matches!(self.theme, BiomeTheme::Hell | BiomeTheme::Desert) && file.contains("/fog_");
        let linear = is_fog || file.ends_with("/sky_0.rgba");
        self.images.add(load_image(self.root, file, linear))
    }

    /// `piece` with the pictures of `file` for all skies.
    fn dress(&mut self, file: &str, mut piece: L1Piece) -> L1Piece {
        let first = self.first.and_then(|sky| self.in_look(file, sky.slug()));
        piece.image = first.unwrap_or_else(|| self.load(file));
        for sky in self.later.clone() {
            let picture = self.in_look(file, sky.slug());
            piece.later.extend(picture.map(|picture| (sky, picture)));
        }
        if Sky::storms(self.theme, self.first) {
            piece.lit = self.in_look(file, "lightning");
        }
        piece
    }

    fn list(&mut self, defs: &[PieceDef]) -> Vec<L1Piece> {
        let dressed = defs
            .iter()
            .map(|&def| self.dress(def.file, place(def, Handle::default())));
        dressed.collect()
    }

    /// The pieces of `biomes/<place>` with their tags.
    fn manifest(&mut self, place: &str) -> Vec<(String, L1Piece)> {
        let file = self.root.join(format!("biomes/{place}/bg/manifest.txt"));
        let text = vfs::read_string(&file).unwrap_or_default();
        let lines = text.lines().filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let &[tag, file, ref numbers @ ..] = parts.as_slice() else {
                return None;
            };
            let numbers: Result<Vec<f32>, _> = numbers.iter().map(|part| part.parse()).collect();
            let &[x, y, w, h, px, py] = numbers.ok()?.as_slice() else {
                return None;
            };
            let piece = L1Piece {
                image: Handle::default(),
                center: Vec2::new(x + w * 0.5, y + h * 0.5),
                size: Vec2::new(w, h),
                parallax: Vec2::new(px, py),
                later: vec![],
                lit: None,
            };
            Some((tag.to_string(), self.dress(file, piece)))
        });
        lines.collect()
    }
}

pub(crate) fn load_list(
    root: &Path,
    defs: &[PieceDef],
    images: &mut Assets<Image>,
    linear: bool,
) -> Vec<L1Piece> {
    defs.iter()
        .map(|&d| load_piece(root, d, images, linear))
        .collect()
}

/// Background prefabs used by the active biome (`Level1a` Jungle or extracted
/// `ThemeHolder` prefabs for City, BurningJungle, Forest, and Hell).
#[derive(Resource, Clone)]
pub struct L1Background {
    pub sky: Option<L1Piece>,
    pub parallax_clouds: Vec<L1Piece>,
    pub parallax1: Vec<L1Piece>,
    pub parallax2: Vec<L1Piece>,
    pub parallax3: Vec<L1Piece>,
    pub clouds: Vec<L1Piece>,
    pub trees_background: Vec<L1Piece>,
    pub tree_bushes_background: Vec<L1Piece>,
    pub foliage_background: Vec<L1Piece>,
    pub biome_trees: Vec<L1Piece>,
    /// `cityBackgroundProps` with their depths.
    pub city_props: Vec<(f32, L1Piece)>,
    /// `desertParallax` (`DoodadType.DesertParallax = 95`) with their depths.
    pub desert_parallax: Vec<(f32, L1Piece)>,
    /// `desertParallaxFiller` (`DoodadType.DesertParallaxFiller = 96`) with their depths.
    pub desert_filler: Vec<(f32, L1Piece)>,
    /// The fog (`fog_<DoodadType>_<variation>`), the caves (`cave_<DoodadType>_<variation>`),
    /// and the falling sinners of Hell (`denizen_<variation>_<kind>`) with their depths.
    pub by_name: HashMap<String, (f32, L1Piece)>,
}

impl L1Background {
    fn load(backdrops: &mut Backdrops) -> Self {
        Self {
            sky: backdrops.list(level1_prefabs::SKY).into_iter().next(),
            parallax_clouds: backdrops.list(level1_prefabs::PARALLAX_CLOUDS),
            parallax1: backdrops.list(level1_prefabs::PARALLAX1),
            parallax2: backdrops.list(level1_prefabs::PARALLAX2),
            parallax3: backdrops.list(level1_prefabs::PARALLAX3),
            clouds: backdrops.list(level1_prefabs::CLOUDS),
            trees_background: backdrops.list(level1_prefabs::TREES_BACKGROUND),
            tree_bushes_background: backdrops.list(level1_prefabs::TREE_BUSHES_BACKGROUND),
            foliage_background: backdrops.list(level1_prefabs::FOLIAGE_BACKGROUND),
            biome_trees: Vec::new(),
            city_props: Vec::new(),
            desert_parallax: Vec::new(),
            desert_filler: Vec::new(),
            by_name: HashMap::new(),
        }
    }

    pub fn load_for_level(root: &Path, level: &LevelData, images: &mut Assets<Image>) -> Self {
        let theme = level.biome_theme();
        let mut backdrops = Backdrops {
            root,
            images,
            theme,
            first: Sky::at_start(theme, level.meta.weather),
            later: Sky::later(level),
        };
        let mut out = Self::load_theme(&mut backdrops);
        if level.doodads.iter().any(|d| CAVES.contains(&d.dtype)) {
            out.name(backdrops.manifest("caves"));
        }
        out
    }

    /// The land under a helicopter.
    pub fn load_for_flight(root: &Path, to: Territory, images: &mut Assets<Image>) -> Self {
        Self::load_theme(&mut Backdrops {
            root,
            images,
            theme: to.theme(),
            first: Some(to.sky()),
            later: vec![],
        })
    }

    fn load_theme(backdrops: &mut Backdrops) -> Self {
        if backdrops.theme == BiomeTheme::Jungle {
            return Self::load(backdrops);
        }
        let pieces = backdrops.manifest(backdrops.theme.slug());
        if !pieces.iter().any(|(tag, _)| tag == "sky") {
            return Self::load(backdrops);
        }
        let mut out = Self {
            sky: None,
            parallax_clouds: Vec::new(),
            parallax1: Vec::new(),
            parallax2: Vec::new(),
            parallax3: Vec::new(),
            clouds: Vec::new(),
            trees_background: Vec::new(),
            tree_bushes_background: Vec::new(),
            foliage_background: Vec::new(),
            biome_trees: Vec::new(),
            city_props: Vec::new(),
            desert_parallax: Vec::new(),
            desert_filler: Vec::new(),
            by_name: HashMap::new(),
        };
        let mut named = vec![];
        for (tag, piece) in pieces {
            match tag.as_str() {
                "sky" => out.sky = out.sky.or(Some(piece)),
                "parallax_clouds" => out.parallax_clouds.push(piece),
                "parallax1" => out.parallax1.push(piece),
                "parallax2" => out.parallax2.push(piece),
                "parallax3" => out.parallax3.push(piece),
                "clouds" => out.clouds.push(piece),
                "trees_background" => out.trees_background.push(piece),
                "tree_bushes_background" => out.tree_bushes_background.push(piece),
                "foliage_background" => out.foliage_background.push(piece),
                "trees" => out.biome_trees.push(piece),
                _ => named.push((tag, piece)),
            }
        }
        out.name(named);
        out
    }

    /// Those whose tags end with their depths.
    fn name(&mut self, pieces: Vec<(String, L1Piece)>) {
        for (tag, piece) in pieces {
            let Some((name, depth)) = tag.rsplit_once('_') else {
                continue;
            };
            let Ok(depth) = depth.parse() else {
                continue;
            };
            if name == "prop" {
                self.city_props.push((depth, piece));
            } else if name == "desert_parallax" {
                self.desert_parallax.push((depth, piece));
            } else if name == "desert_filler" {
                self.desert_filler.push((depth, piece));
            } else {
                self.by_name.insert(name.to_string(), (depth, piece));
            }
        }
    }
}

/// Authentic biome-specific terrain tiles extracted from `/Applications/Broforce.app`
/// (`City`, `Hell`, and `Alien` atlases).
#[derive(Clone, Default)]
pub struct BiomeTileSprites {
    pub hell_falling: Handle<Image>,
    pub alien_dirt: Handle<Image>,
    pub alien_flesh: Handle<Image>,
    pub alien_ladder: Handle<Image>,
}

impl BiomeTileSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let opt = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [120, 120, 120, 255].repeat(4), false)),
            }
        };
        Self {
            hell_falling: opt("biomes/tiles/hell_falling.rgba", images),
            alien_dirt: opt("biomes/tiles/alien_dirt.rgba", images),
            alien_flesh: opt("biomes/tiles/alien_flesh.rgba", images),
            alien_ladder: opt("biomes/tiles/alien_ladder.rgba", images),
        }
    }
}

/// `BridgeWithGirders`.
pub struct BridgeSprites {
    /// 3 rows (whole, without the left or the right neighbour) of 2.
    pub deck: Vec<L1Piece>,
    /// Under a bridge below another one: 5 rows (whole, the left or the right
    /// neighbour gone, the left or the right end) of 6.
    pub support: Vec<L1Piece>,
    pub railing: Vec<L1Piece>,
    pub right_end: Vec<L1Piece>,
    pub left_end: Vec<L1Piece>,
    pub hanging: Vec<L1Piece>,
}

/// Level 1 terrain prefab sets, bridges, ladders, biome tiles and foreground doodads.
#[derive(Resource)]
pub struct L1TerrainSprites {
    pub sets: terrain_sets::TerrainSets,
    pub biome_tiles: BiomeTileSprites,
    pub burning_trees: Vec<L1Piece>,
    pub hell_trees: Vec<L1Piece>,
    pub desert_trees: Vec<L1Piece>,
    pub rope_bridge: BridgeSprites,
    pub plank_bridge: BridgeSprites,
    pub forest_bridge: BridgeSprites,
    pub metal_bridge: BridgeSprites,
    pub stone_bridge: BridgeSprites,
    pub ladders: Vec<L1Piece>,
    pub trees: Vec<L1Piece>,
    pub crate_doodads: Vec<L1Piece>,
    pub cage_broken: Option<L1Piece>,
    pub cage_hobro: Option<L1Piece>,
    pub flagpole: Option<L1Piece>,
    pub flag_sheet: Option<L1Piece>,
    pub truck: Option<L1Piece>,
    pub falling_block: Handle<Image>,
    pub propane_barrel: Handle<Image>,
    pub roof_block: Handle<Image>,
    pub roof_grass: Handle<Image>,
    pub roof_thatch: Handle<Image>,
    pub roof_factory: Handle<Image>,
    pub roof_desert: Handle<Image>,
    pub roof_desert_red: Handle<Image>,
    pub boards_wood: Handle<Image>,
    pub boards_metal: Handle<Image>,
    pub hut_broken_top: Handle<Image>,
    /// 8 pictures in a row.
    pub city_vent: Handle<Image>,
    pub city_bathroom: Handle<Image>,
    pub shaft: Handle<Image>,
    /// Whole ones, and the tops of a heap.
    pub sandbag: Handle<Image>,
    pub small_cage: Handle<Image>,
    pub tyre: Handle<Image>,
    /// The pictures of [`crate::big_blocks::part`].
    pub statue: Handle<Image>,
    pub statue_hell: Handle<Image>,
    /// 10x6 pictures of the inside of alien earth.
    pub alien_centre: Handle<Image>,
    /// The pictures of [`crate::alien_earth::bones`].
    pub alien_bones: Handle<Image>,
    /// The four edges of alien earth around a hole of 16x16.
    pub alien_broken: Handle<Image>,
    /// The pictures of [`crate::alien_flesh::Regrowth`].
    pub flesh_growth: Handle<Image>,
    /// The pictures of [`crate::mouth_pipes::Mouth`] and [`crate::mouth_pipes::Bulge`].
    pub mouth: Handle<Image>,
    pub pipe_bulge: Handle<Image>,
    pub steel_block: Handle<Image>,
    /// `CrateBlock.ammoMaterial*` (`16×16`) for TimeSlow, RCCar, Airstrike,
    /// MechDrop, AlienPheromones, and Steroids.
    pub crate_supply: [Handle<Image>; 6],
}

impl L1TerrainSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        Self::load_filtered(root, None, images)
    }

    /// Loads only the terrain sets and biome tree atlases needed for `level`.
    pub fn load_for_level(root: &Path, level: &LevelData, images: &mut Assets<Image>) -> Self {
        Self::load_filtered(root, Some(level), images)
    }

    fn load_filtered(root: &Path, level: Option<&LevelData>, images: &mut Assets<Image>) -> Self {
        let mut ladders = load_list(root, level1_prefabs::LADDER_0, images, false);
        ladders.extend(load_list(root, level1_prefabs::LADDER_1, images, false));
        let load_biome_trees = |slug: &str, images: &mut Assets<Image>| -> Vec<L1Piece> {
            let path = root.join("biomes").join(slug).join("bg/manifest.txt");
            let Ok(text) = vfs::read_string(&path) else {
                return Vec::new();
            };
            text.lines()
                .filter_map(|line| {
                    let p: Vec<&str> = line.split_whitespace().collect();
                    if p.len() != 8 || p[0] != "trees" {
                        return None;
                    }
                    let ox: f32 = p[2].parse().ok()?;
                    let oy: f32 = p[3].parse().ok()?;
                    let w: f32 = p[4].parse().ok()?;
                    let h: f32 = p[5].parse().ok()?;
                    Some(L1Piece {
                        image: images.add(load_image(root, p[1], false)),
                        center: Vec2::new(ox + w * 0.5, oy + h * 0.5),
                        size: Vec2::new(w, h),
                        parallax: Vec2::ZERO,
                        later: vec![],
                        lit: None,
                    })
                })
                .collect()
        };
        let sheet = |name: &str, images: &mut Assets<Image>| {
            let path = format!("env/l1/terrain/{name}.rgba");
            images.add(load_image(root, &path, false))
        };
        let bridge = |defs: [&[PieceDef]; 5], hanging, images: &mut Assets<Image>| {
            let [deck, support, railing, right_end, left_end] =
                defs.map(|defs| load_list(root, defs, images, false));
            BridgeSprites {
                deck,
                support,
                railing,
                right_end,
                left_end,
                hanging: load_list(root, hanging, images, false),
            }
        };
        let theme = level.map(LevelData::biome_theme);
        let sets = match level {
            Some(lvl) => terrain_sets::TerrainSets::load_for_level(root, images, lvl),
            None => terrain_sets::TerrainSets::load(root, images),
        };
        Self {
            sets,
            biome_tiles: BiomeTileSprites::load(root, images),
            burning_trees: if theme.is_none() || theme == Some(BiomeTheme::BurningJungle) {
                load_biome_trees("burning_jungle", images)
            } else {
                Vec::new()
            },
            hell_trees: if theme.is_none() || theme == Some(BiomeTheme::Hell) {
                load_biome_trees("hell", images)
            } else {
                Vec::new()
            },
            desert_trees: if theme.is_none() || theme == Some(BiomeTheme::Desert) {
                load_biome_trees("desert", images)
            } else {
                Vec::new()
            },
            rope_bridge: bridge(
                terrain_prefabs::ROPE_BRIDGE_SET,
                level1_prefabs::BRIDGE_HANGING,
                images,
            ),
            plank_bridge: bridge(
                terrain_prefabs::PLANK_BRIDGE_SET,
                level1_prefabs::BRIDGE_HANGING,
                images,
            ),
            forest_bridge: bridge(terrain_prefabs::FOREST_BRIDGE_SET, &[], images),
            metal_bridge: bridge(terrain_prefabs::METAL_BRIDGE_SET, &[], images),
            stone_bridge: bridge(terrain_prefabs::STONE_BRIDGE_SET, &[], images),
            ladders,
            trees: level1_prefabs::TREES
                .iter()
                .map(|&def| load_tree(root, def, images))
                .collect(),
            crate_doodads: load_list(root, level1_prefabs::CRATE_DOODADS, images, false),
            cage_broken: level1_prefabs::CAGE_BROKEN
                .first()
                .map(|&d| load_piece(root, d, images, false)),
            cage_hobro: level1_prefabs::CAGE_HOBRO
                .first()
                .map(|&d| load_piece(root, d, images, false)),
            flagpole: level1_prefabs::FLAGPOLE
                .first()
                .map(|&d| load_piece(root, d, images, false)),
            flag_sheet: level1_prefabs::FLAG_SHEET
                .first()
                .map(|&d| load_piece(root, d, images, false)),
            truck: level1_prefabs::TRUCK
                .first()
                .map(|&d| load_piece(root, d, images, false)),
            falling_block: images.add(load_image(root, "props/falling_block.rgba", false)),
            propane_barrel: images.add(load_image(root, "props/propane_barrel.rgba", false)),
            roof_block: images.add(load_image(root, "props/roof_block.rgba", false)),
            roof_grass: sheet("roof_grass", images),
            roof_thatch: sheet("roof_thatch", images),
            roof_factory: sheet("roof_factory", images),
            roof_desert: sheet("roof_desert", images),
            roof_desert_red: sheet("roof_desert_red", images),
            boards_wood: sheet("boards_wood", images),
            boards_metal: sheet("boards_metal", images),
            hut_broken_top: sheet("hut_broken_top", images),
            city_vent: sheet("city_vent", images),
            city_bathroom: sheet("city_bathroom", images),
            shaft: sheet("shaft", images),
            sandbag: sheet("sandbag", images),
            small_cage: sheet("small_cage", images),
            tyre: sheet("tyre", images),
            statue: sheet("statue", images),
            statue_hell: sheet("statue_hell", images),
            alien_centre: sheet("alien_centre", images),
            alien_bones: sheet("alien_bones", images),
            alien_broken: sheet("alien_broken", images),
            flesh_growth: sheet("alien_flesh_regen", images),
            mouth: sheet("mouth", images),
            pipe_bulge: sheet("mouth_pipe_bulge", images),
            steel_block: images.add(load_image(root, "props/steel_block.rgba", false)),
            crate_supply: [
                images.add(load_image(
                    root,
                    "biomes/interactive/crate_timeslow.rgba",
                    false,
                )),
                images.add(load_image(
                    root,
                    "biomes/interactive/crate_rccar.rgba",
                    false,
                )),
                images.add(load_image(
                    root,
                    "biomes/interactive/crate_airstrike.rgba",
                    false,
                )),
                images.add(load_image(
                    root,
                    "biomes/interactive/crate_mechdrop.rgba",
                    false,
                )),
                images.add(load_image(
                    root,
                    "biomes/interactive/crate_pheromones.rgba",
                    false,
                )),
                images.add(load_image(
                    root,
                    "biomes/interactive/crate_steroids.rgba",
                    false,
                )),
            ],
        }
    }
}

/// Original HUD textures: active bro portrait (calm + firing grimaces + dead
/// skull), grenade pip and 04B_11 text.
#[derive(Resource, Clone)]
pub struct HudSprites {
    pub avatar: Handle<Image>,
    pub fire_avatar_1: Handle<Image>,
    pub fire_avatar_2: Handle<Image>,
    pub dead_avatar: Handle<Image>,
    pub alt_avatar: Option<Handle<Image>>,
    pub grenade: Handle<Image>,
    pub rescue_circle: Handle<Image>,
    pub rescue_plus1: Handle<Image>,
    pub lives: Vec<Handle<Image>>,
    pub white: Handle<Image>,
}

fn load_avatar_variant(
    root: &Path,
    images: &mut Assets<Image>,
    id: usize,
    suffix: &str,
    fallback: &Handle<Image>,
) -> Handle<Image> {
    let path = root.join(format!("props/avatar_{id}_{suffix}.rgba"));
    match read_rgba_file(&path) {
        Ok((w, h, pixels)) => images.add(rgba_to_image(w, h, pixels, false)),
        Err(_) => fallback.clone(),
    }
}

fn load_optional_image(
    root: &Path,
    images: &mut Assets<Image>,
    rel: &str,
) -> Option<Handle<Image>> {
    let path = root.join(rel);
    read_rgba_file(&path)
        .ok()
        .map(|(w, h, pixels)| images.add(rgba_to_image(w, h, pixels, false)))
}

fn load_alt_avatar(root: &Path, images: &mut Assets<Image>, id: usize) -> Option<Handle<Image>> {
    match id {
        10 => load_optional_image(root, images, "props/avatar_10_metal.rgba"),
        13 => load_optional_image(root, images, "props/avatar_13_bloody.rgba"),
        _ => None,
    }
}

impl HudSprites {
    pub fn refresh(&mut self, root: &Path, images: &mut Assets<Image>, def: &bro_defs::BroDef) {
        self.avatar = images.add(load_image(root, def.avatar, false));
        self.fire_avatar_1 = load_avatar_variant(root, images, def.id, "fire1", &self.avatar);
        self.fire_avatar_2 = load_avatar_variant(root, images, def.id, "fire2", &self.avatar);
        self.dead_avatar = images.add(load_image(root, def.dead_avatar, false));
        self.alt_avatar = load_alt_avatar(root, images, def.id);
        self.grenade = images.add(load_image(root, def.icon, false));
    }

    pub fn load(root: &Path, images: &mut Assets<Image>, def: &bro_defs::BroDef) -> Self {
        let avatar = images.add(load_image(root, def.avatar, false));
        let fire_avatar_1 = load_avatar_variant(root, images, def.id, "fire1", &avatar);
        let fire_avatar_2 = load_avatar_variant(root, images, def.id, "fire2", &avatar);
        let alt_avatar = load_alt_avatar(root, images, def.id);
        let white = images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false));
        let rescue_circle = load_optional_image(root, images, "props/hud_savelife_circle.rgba")
            .unwrap_or_else(|| white.clone());
        let rescue_plus1 = load_optional_image(root, images, "props/hud_savelife_plus1.rgba")
            .unwrap_or_else(|| white.clone());
        Self {
            avatar,
            fire_avatar_1,
            fire_avatar_2,
            dead_avatar: images.add(load_image(root, def.dead_avatar, false)),
            alt_avatar,
            grenade: images.add(load_image(root, def.icon, false)),
            rescue_circle,
            rescue_plus1,
            lives: (0..10)
                .map(|d| {
                    images.add(load_image(
                        root,
                        &format!("props/hud_lives_{d}.rgba"),
                        false,
                    ))
                })
                .collect(),
            white,
        }
    }
}

/// Base sprite sheet kind used as a fallback when an extra sheet file is absent.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraBase {
    Body,
    Gun,
}

/// Extra per-bro sprite sheets in the exact same order as `EXTRA_SHEETS` in
/// `scripts/extract_bro_defs.py`. A missing file falls back to the base sheet
/// of that kind so indices never shift.
pub fn extra_sheets(id: usize) -> &'static [(&'static str, ExtraBase)] {
    match id {
        12 => &[("bros/12_armless.rgba", ExtraBase::Body)],
        20 => &[("bros/20_gun_disarmed.rgba", ExtraBase::Gun)],
        21 => &[("bros/21_gun_cooking.rgba", ExtraBase::Gun)],
        25 => &[("bros/25_balaclava.rgba", ExtraBase::Body)],
        26 => &[
            ("bros/26_cannon.rgba", ExtraBase::Gun),
            ("bros/26_ring.rgba", ExtraBase::Gun),
            ("bros/26_glitch.rgba", ExtraBase::Body),
            ("bros/26_target.rgba", ExtraBase::Gun),
            ("bros/26_symbols.rgba", ExtraBase::Gun),
        ],
        28 => &[("bros/28_gun_disarmed.rgba", ExtraBase::Gun)],
        33 => &[
            ("bros/33_tank.rgba", ExtraBase::Body),
            ("bros/33_tank_gun.rgba", ExtraBase::Gun),
        ],
        38 => &[
            ("bros/38_bloody.rgba", ExtraBase::Body),
            ("bros/38_mouth.rgba", ExtraBase::Body),
            ("bros/38_mouth_bloody.rgba", ExtraBase::Body),
            ("bros/38_mouth_gun.rgba", ExtraBase::Gun),
            ("bros/38_teleport_in.rgba", ExtraBase::Body),
        ],
        39 => &[
            ("bros/39_halo.rgba", ExtraBase::Body),
            ("bros/39_viscera.rgba", ExtraBase::Body),
        ],
        40 => &[
            ("bros/40_guitar.rgba", ExtraBase::Gun),
            ("bros/40_campa.rgba", ExtraBase::Body),
            ("bros/40_campa_guitar.rgba", ExtraBase::Gun),
            ("bros/40_quino.rgba", ExtraBase::Body),
            ("bros/40_quino_guitar.rgba", ExtraBase::Gun),
        ],
        #[cfg(test)]
        usize::MAX => &[
            ("bros/test_missing_body.rgba", ExtraBase::Body),
            ("bros/test_missing_gun.rgba", ExtraBase::Gun),
        ],
        _ => &[],
    }
}

/// Active hero sprite sheets (loaded from the selected `BroDef`) and shared
/// friendly bullet / P1 bubble textures.
#[derive(Resource, Clone)]
pub struct PlayerSprites {
    pub body: Handle<Image>,
    pub gun: Handle<Image>,
    pub alt_body: Option<Handle<Image>>,
    pub alt_gun: Option<Handle<Image>>,
    pub extra: Vec<Handle<Image>>,
    pub projectile: Option<Handle<Image>>,
    pub special: Option<Handle<Image>>,
    pub alt_special: Option<Handle<Image>>,
    pub indicator: Handle<Image>,
    pub grenade: Handle<Image>,
}

impl PlayerSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>, def: &bro_defs::BroDef) -> Self {
        Self::load_for_slot(root, images, def, 0)
    }

    pub fn load_for_slot(
        root: &Path,
        images: &mut Assets<Image>,
        def: &bro_defs::BroDef,
        slot: u8,
    ) -> Self {
        let (alt_body, alt_gun) = match def.id {
            10 => (
                load_optional_image(root, images, "bros/10_metal_body.rgba"),
                load_optional_image(root, images, "bros/10_metal_gun.rgba"),
            ),
            15 => (
                load_optional_image(root, images, "bros/15_murphy_body.rgba"),
                load_optional_image(root, images, "bros/15_connolly_gun.rgba"),
            ),
            26 => (
                load_optional_image(root, images, "bros/26_stealth_body.rgba"),
                load_optional_image(root, images, "bros/26_stealth_gun.rgba"),
            ),
            _ => (None, None),
        };
        let alt_special = match def.id {
            3 | 47 => load_optional_image(root, images, "special/7.rgba"),
            8 => load_optional_image(root, images, "props/neuraliser_beam.rgba"),
            12 => load_optional_image(root, images, "props/indiana_whip_rope.rgba"),
            14 => load_optional_image(root, images, "props/anderbro_return_zone.rgba"),
            25 => load_optional_image(root, images, "special/25_teargas.rgba"),
            _ => None,
        };
        let body = images.add(load_image(root, def.body, false));
        let gun = images.add(load_image(
            root,
            def.gun.unwrap_or("bros/0_gun.rgba"),
            false,
        ));
        let extra = extra_sheets(def.id)
            .iter()
            .map(|&(rel, base)| {
                load_optional_image(root, images, rel).unwrap_or_else(|| match base {
                    ExtraBase::Body => body.clone(),
                    ExtraBase::Gun => gun.clone(),
                })
            })
            .collect();
        Self {
            body,
            gun,
            alt_body,
            alt_gun,
            extra,
            projectile: def
                .projectile
                .sprite
                .map(|rel| images.add(load_image(root, rel, false))),
            special: def
                .special
                .sprite
                .map(|rel| images.add(load_image(root, rel, false))),
            alt_special,
            indicator: {
                let bubble_rel = match slot {
                    1 => "props/p2_bubble_strip.rgba",
                    2 => "props/p3_bubble_strip.rgba",
                    3 => "props/p4_bubble_strip.rgba",
                    _ => "props/p1_bubble_strip.rgba",
                };
                load_optional_image(root, images, bubble_rel).unwrap_or_else(|| {
                    images.add(load_image(root, "props/p1_bubble_strip.rgba", false))
                })
            },
            grenade: images.add(load_image(root, "proj/grenade.rgba", false)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{CAMPAIGN_MISSIONS, load_mission_level};

    #[test]
    fn backdrops_have_the_looks_of_the_skies_of_the_level() {
        let root = local_assets_dir();
        if !root.join("weather").exists() {
            return;
        }
        let load = |id: &str| {
            let index = CAMPAIGN_MISSIONS.iter().position(|m| m.id == id);
            let level = load_mission_level(&root, index.unwrap());
            let mut images = Assets::<Image>::default();
            let bg = L1Background::load_for_level(&root, &level, &mut images);
            (bg, images)
        };
        let is = |images: &Assets<Image>, image: &Handle<Image>, file: &str| {
            let (_, _, pixels) = read_rgba_file(&root.join(file)).unwrap();
            images.get(image).unwrap().data.as_deref() == Some(&*pixels)
        };
        // The last level burns until its night falls.
        let (bg, images) = load("level_megasatan");
        let sky = bg.sky.unwrap();
        assert!(is(&images, &sky.image, "weather/hell/burning/sky_0.rgba"));
        let [(Sky::Night, night)] = &sky.later[..] else {
            panic!("{:?}", sky.later);
        };
        assert!(is(&images, night, "weather/hell/night/sky_0.rgba"));
        // An ordinary sky until its portal opens.
        let (bg, images) = load("level_hell_portal");
        let sky = bg.sky.unwrap();
        assert!(is(&images, &sky.image, "biomes/hell/bg/sky_0.rgba"));
        assert_eq!(sky.later[0].0, Sky::Night);
        assert!(load("level_city1").0.sky.unwrap().later.is_empty());
        // The jungle has its own files.
        let (bg, images) = load("level_sandworm");
        let sky = bg.sky.unwrap();
        assert!(is(
            &images,
            &sky.image,
            crate::assets::level1_prefabs::SKY[0].file
        ));
        assert_eq!(sky.later[0].0, Sky::Overcast);
        // Clouds of a storm.
        let lit = |bg: &L1Background| bg.clouds.iter().any(|cloud| cloud.lit.is_some());
        assert!(lit(&load("level_goliath").0));
        assert!(!lit(&load("level_turrets").0));
        // The trees in front, which stay for all levels.
        let trees = L1TerrainSprites::load(&root, &mut Assets::default()).trees;
        assert_eq!(trees.len(), 6);
        for tree in trees {
            assert_eq!(tree.later.len(), 1);
            assert_eq!(tree.later[0].0, Sky::Overcast);
        }
    }

    #[test]
    fn bro_defs_match_rambro_prefab_and_cover_all_48_slots() {
        use super::bro_defs::{BROS, by_id};
        assert_eq!(BROS.len(), 48);
        let r = by_id(0).expect("Rambro");
        assert_eq!(r.name, "Rambro");
        assert_eq!(r.speed, 110.0);
        assert_eq!(r.jump_force, 260.0);
        assert_eq!(r.fire_rate, 0.1);
        assert_eq!(r.max_fall_speed, -400.0);
        assert_eq!(r.special_ammo, 6);
        assert!(r.use_new_frames);
        assert!(r.use_new_ducking_frames);
        assert!(!r.use_new_ladder_climbing_frames);
        assert!(r.use_new_knife_climbing_frames);
        assert!(BROS.iter().all(|b| b.speed > 0.0 && b.jump_force > 0.0));
    }

    #[test]
    fn bro_projectiles_match_original_prefabs() {
        use super::bro_defs::{BROS, by_id};
        let rambro = by_id(0).unwrap().projectile;
        assert_eq!(rambro.class, "BulletRambro");
        assert_eq!(rambro.damage, 1);
        assert!((rambro.life - 0.45).abs() < 1e-3);
        assert_eq!(rambro.frames, 5, "only the 5 filled sheet frames");
        assert!(rambro.affect_scenery);
        let brommando = by_id(1).unwrap().projectile;
        assert_eq!(brommando.class, "Rocket");
        assert_eq!(brommando.damage, 10);
        assert!((brommando.life - 0.62).abs() < 1e-3);
        let broracus = by_id(2).unwrap().projectile;
        assert_eq!(broracus.class, "FlameBullet");
        assert_eq!(broracus.sprite, Some("proj/2.rgba"));
        assert_eq!(broracus.frames, 10);
        let seth = by_id(38).unwrap().projectile;
        assert_eq!(seth.class, "SlimeDrop");
        assert!(!seth.affect_scenery);
        let xebro = by_id(35).unwrap().projectile;
        assert_eq!(xebro.class, "None");
        assert!(xebro.sprite.is_none());
        assert_eq!(xebro.damage, 5, "Xebro enemySwordDamage");
        assert!((xebro.life - 0.09).abs() < 1e-3);
        assert!(xebro.wide && !xebro.affect_scenery);
        assert_eq!(xebro.max_penetrations, 8);
        let satchel = by_id(5).unwrap().projectile;
        assert_eq!(satchel.class, "SachelPack");
        assert_eq!(satchel.gravity, 600.0);
        assert!((satchel.bounce_x - 0.7).abs() < 1e-3);
        assert!((satchel.bounce_y - 0.3).abs() < 1e-3);
        assert!((satchel.friction - 0.4).abs() < 1e-3);
        let bomb = by_id(36).unwrap().projectile;
        assert_eq!(bomb.class, "DemolitionBroBomb");
        assert_eq!(bomb.gravity, 600.0);
        assert!((bomb.bounce_x - 0.75).abs() < 1e-3);
        // `GrenadeStickyPrimary.ApplyGravity` (`GrenadeStickyPrimary.cs:29-32`): `yI -= 500f * t`.
        let sticky = by_id(43).unwrap().projectile;
        assert_eq!(sticky.class, "GrenadeStickyPrimary");
        assert_eq!(sticky.gravity, 500.0);
        assert!((sticky.bounce_y - 0.5).abs() < 1e-3);
        // `ColJamesBrodock.prefab primaryGrenade` (`GrenadePrimaryFire`, damage 15, range 40, frictionM 0.6).
        let broddock = by_id(21).unwrap().projectile;
        assert_eq!(broddock.class, "GrenadePrimaryFire");
        assert_eq!(broddock.damage, 15);
        assert_eq!(broddock.explode_range, 40.0);
        assert_eq!(broddock.gravity, 600.0);
        assert!((broddock.life - 1.5).abs() < 1e-3);
        assert!((broddock.friction - 0.6).abs() < 1e-3);
        let slime = by_id(38).unwrap().projectile;
        assert_eq!(slime.gravity, 1800.0);
        assert!(
            BROS.iter()
                .all(|b| b.projectile.life > 0.0 && b.projectile.damage >= 1)
        );
        let rambro_s = by_id(0).unwrap().special;
        assert_eq!(rambro_s.class, "Grenade");
        assert_eq!(rambro_s.damage, 25);
        assert_eq!(rambro_s.range, 48.0);
        assert!(rambro_s.sprite.is_some());
        assert_eq!(by_id(1).unwrap().special.class, "DrunkRocket");
        assert_eq!(by_id(2).unwrap().special.class, "GrenadeCluster");
        assert_eq!(by_id(2).unwrap().special.range, 35.0);
        assert_eq!(by_id(4).unwrap().special.class, "FlashBang");
        assert_eq!(by_id(5).unwrap().special.class, "SachelPackTurkey");
        assert_eq!(by_id(5).unwrap().special.frame_w, 32.0);
        assert_eq!(by_id(6).unwrap().name, "Brade");
        assert_eq!(by_id(6).unwrap().special.class, "BladeDash");
        assert_eq!(by_id(7).unwrap().special.class, "RemoteRocket");
        assert_eq!(by_id(8).unwrap().projectile.class, "NoisyCricket");
        assert_eq!(by_id(8).unwrap().special.class, "Neuraliser");
        assert_eq!(by_id(9).unwrap().special.class, "GrenadeHologram");
        // `CherryBroling.prefab rocketGrenade` (`Rocket`, `damage = 10`, `range = 48.0`)
        // & `projectile` (`BulletRambro`, `damage = 2`, `life = 0.35`).
        let cherry_p = by_id(22).unwrap().projectile;
        assert_eq!(cherry_p.class, "BulletRambro");
        assert_eq!(cherry_p.damage, 2);
        assert!((cherry_p.life - 0.35).abs() < 1e-3);
        let cherry_s = by_id(22).unwrap().special;
        assert_eq!(cherry_s.class, "Rocket");
        assert_eq!(cherry_s.damage, 10);
        assert_eq!(cherry_s.range, 48.0);
        assert!(cherry_s.sprite.is_some());
        assert_eq!(by_id(23).unwrap().special.class, "Boomerang");
        // `TheBrode.cs:15, 254` & `TheBrode.prefab throwingKnife` (`damage = 3`, `range = 0`).
        let brode_s = by_id(24).unwrap().special;
        assert_eq!(brode_s.class, "TheBrode");
        assert_eq!(brode_s.damage, 3);
        assert_eq!(brode_s.range, 0.0);
        assert!(brode_s.sprite.is_some());
        assert_eq!(by_id(25).unwrap().special.class, "MartiniGlass");
        assert_eq!(by_id(32).unwrap().special.class, "GrenadeMolotov");
        assert_eq!(by_id(32).unwrap().special.range, 64.0);
        // `TankBro.prefab specialGrenade` (`GrenadeAirstrike`, `callInTank = 1`, damage 25, range 48)
        // & `projectile` (`RocketTankbro`, damage 2, life 0.6).
        let tank_p = by_id(33).unwrap().projectile;
        assert_eq!(tank_p.class, "RocketTankbro");
        assert_eq!(tank_p.damage, 2);
        assert!((tank_p.life - 0.6).abs() < 1e-3);
        let tank_s = by_id(33).unwrap().special;
        assert_eq!(tank_s.class, "GrenadeAirstrike");
        assert_eq!(tank_s.damage, 25);
        assert_eq!(tank_s.range, 48.0);
        // `DemolitionBro.prefab specialGrenade` (`DemolitionBroFreezeBomb`: `FlashBang`,
        // `damage = 25`, `range = 48.0`).
        let demo_s = by_id(36).unwrap().special;
        assert_eq!(demo_s.class, "FlashBang");
        assert_eq!(demo_s.damage, 25);
        assert_eq!(demo_s.range, 48.0);
        let burt_s = by_id(37).unwrap().special;
        assert_eq!(burt_s.class, "BulletGuidedRobrocop");
        assert_eq!(burt_s.damage, 25);
        assert!(burt_s.sprite.is_some());
        // `BrondleFly.cs:233-349` & `BrondleFly.prefab teleportOutAnimation` (`BrondleFly_teleport`,
        // damage = 0, range = 0; unit telefrag is direct 500-force damage, not an explosion).
        let seth_s = by_id(38).unwrap().special;
        assert_eq!(seth_s.class, "BrondleFly");
        assert_eq!(seth_s.damage, 0);
        assert_eq!(seth_s.range, 0.0);
        assert!(seth_s.sprite.is_some());
        // `Broffy.prefab specialGrenade` (`GrenadeTearGas`, `isHolyWater = 1`, `damage = 25`, `range = 48`).
        let broffy_s = by_id(39).unwrap().special;
        assert_eq!(broffy_s.class, "GrenadeTearGas");
        assert_eq!(broffy_s.damage, 25);
        assert_eq!(broffy_s.range, 48.0);
        assert_eq!(
            by_id(43).unwrap().special.class,
            "RemoteControlExplosiveCar"
        );
        let xebro_s = by_id(35).unwrap().special;
        assert_eq!(xebro_s.class, "Chakram");
        assert_eq!(xebro_s.damage, 6);
        assert!(xebro_s.sprite.is_some());
        assert!(
            BROS.iter().all(|b| b.special.class != "None"),
            "every playable bro must have an authentic special ability"
        );
    }

    #[test]
    fn asset_spec_points_to_broforce_local_catalog() {
        let spec = asset_spec();
        assert_eq!(spec.app_name, "broforce-rs");
        assert_eq!(spec.display_name, "Broforce");
        assert_eq!(spec.env_prefix, "BROFORCE");
        assert_eq!(spec.local_rel, PathBuf::from("assets/local"));
        assert_eq!(spec.sentinel, PathBuf::from("levels/level1a.full"));
        let (dir, ready) = spec.resolve_dir();
        if PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets/local/levels/level1a.full")
            .exists()
        {
            assert!(ready, "local extracted assets should be discovered");
            assert!(dir.join(&spec.sentinel).exists());
        }
    }

    #[test]
    fn a_picture_of_one_colour_comes_from_its_name() {
        let image = picture_by_name("#3x2:ff8000ff", false).unwrap();
        assert_eq!(image.size(), UVec2::new(3, 2));
        assert_eq!(image.data.unwrap()[..4], [0xff, 0x80, 0, 0xff]);
        for wrong in ["#0x2:ff8000ff", "#65535x65535:0", "#3:0", "../Cargo.toml"] {
            assert!(picture_by_name(wrong, false).is_none(), "{wrong}");
        }
    }
}
