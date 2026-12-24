//! Minimal local asset access for the rewrite.
//!
//! Original Broforce assets are extracted once from `/Applications/Broforce.app`
//! into the git-ignored `assets/local/` directory by the scripts in `scripts/`.
//! Raw sprites are stored as `BRGA`: 4-byte magic, little-endian u32 width,
//! little-endian u32 height, then top-down RGBA8 pixels.

#[allow(dead_code)]
pub mod bro_defs;
#[allow(dead_code)]
pub mod bro_intros;
#[allow(dead_code)]
pub mod level1_prefabs;
pub mod terrain_compat;
pub mod terrain_mask;
pub mod terrain_prefabs;
pub mod terrain_sets;

use std::fs;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use level1_prefabs::PieceDef;

pub const BRGA_MAGIC: &[u8; 4] = b"BRGA";

pub fn local_assets_dir() -> PathBuf {
    let cwd_dir = PathBuf::from("assets/local");
    if cwd_dir.exists() {
        return cwd_dir;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/local")
}

/// Reads a `BRGA` file into `(width, height, rgba_pixels)`.
pub fn read_rgba_file(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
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
    Ok((w, h, bytes[12..].to_vec()))
}

pub fn rgba_to_image(w: u32, h: u32, pixels: Vec<u8>, linear: bool) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = if linear {
        ImageSampler::linear()
    } else {
        ImageSampler::nearest()
    };
    img
}

fn load_image(root: &Path, rel: &str, linear: bool) -> Image {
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
}

fn load_piece(root: &Path, def: PieceDef, images: &mut Assets<Image>, linear: bool) -> L1Piece {
    L1Piece {
        image: images.add(load_image(root, def.file, linear)),
        center: Vec2::new(
            def.offset_x + def.width * 0.5,
            def.offset_y + def.height * 0.5,
        ),
        size: Vec2::new(def.width, def.height),
        parallax: Vec2::new(def.parallax_x, def.parallax_y),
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

/// Background prefabs used by Mission 1 (`Level1a`).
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
}

impl L1Background {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        Self {
            sky: level1_prefabs::SKY
                .first()
                .map(|&d| load_piece(root, d, images, true)),
            parallax_clouds: load_list(root, level1_prefabs::PARALLAX_CLOUDS, images, false),
            parallax1: load_list(root, level1_prefabs::PARALLAX1, images, false),
            parallax2: load_list(root, level1_prefabs::PARALLAX2, images, false),
            parallax3: load_list(root, level1_prefabs::PARALLAX3, images, false),
            clouds: load_list(root, level1_prefabs::CLOUDS, images, false),
            trees_background: load_list(root, level1_prefabs::TREES_BACKGROUND, images, false),
            tree_bushes_background: load_list(
                root,
                level1_prefabs::TREE_BUSHES_BACKGROUND,
                images,
                false,
            ),
            foliage_background: load_list(root, level1_prefabs::FOLIAGE_BACKGROUND, images, false),
        }
    }
}

/// Level 1 terrain prefab sets, bridge, ladders and foreground doodads.
#[derive(Resource)]
pub struct L1TerrainSprites {
    pub sets: terrain_sets::TerrainSets,
    pub bridge_deck: Vec<L1Piece>,
    pub bridge_railing: Vec<L1Piece>,
    pub bridge_railing_right: Option<L1Piece>,
    pub bridge_hanging: Option<L1Piece>,
    pub ladders: Vec<L1Piece>,
    pub trees: Vec<L1Piece>,
    pub tree_bushes: Vec<L1Piece>,
    pub outdoor_doodads: Vec<L1Piece>,
    pub indoor_doodads: Vec<L1Piece>,
    pub crate_doodads: Vec<L1Piece>,
    pub pure_evil_decor: Vec<L1Piece>,
    pub scaffolding_background: Vec<L1Piece>,
    pub cage_broken: Option<L1Piece>,
    pub cage_hobro: Option<L1Piece>,
    pub flagpole: Option<L1Piece>,
    pub flag_sheet: Option<L1Piece>,
    pub truck: Option<L1Piece>,
    pub truck_odd: Option<L1Piece>,
}

impl L1TerrainSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let mut ladders = load_list(root, level1_prefabs::LADDER_0, images, false);
        ladders.extend(load_list(root, level1_prefabs::LADDER_1, images, false));
        Self {
            sets: terrain_sets::TerrainSets::load(root, images),
            bridge_deck: load_list(root, level1_prefabs::BRIDGE_DECK, images, false),
            bridge_railing: load_list(root, level1_prefabs::BRIDGE_RAILING, images, false),
            bridge_railing_right: level1_prefabs::BRIDGE_RAILING_RIGHT
                .first()
                .map(|&d| load_piece(root, d, images, false)),
            bridge_hanging: level1_prefabs::BRIDGE_HANGING
                .first()
                .map(|&d| load_piece(root, d, images, false)),
            ladders,
            trees: load_list(root, level1_prefabs::TREES, images, false),
            tree_bushes: load_list(root, level1_prefabs::TREE_BUSHES, images, false),
            outdoor_doodads: load_list(root, level1_prefabs::OUTDOOR_DOODADS, images, false),
            indoor_doodads: load_list(root, level1_prefabs::INDOOR_DOODADS, images, false),
            crate_doodads: load_list(root, level1_prefabs::CRATE_DOODADS, images, false),
            pure_evil_decor: load_list(root, level1_prefabs::PURE_EVIL_DECOR, images, false),
            scaffolding_background: load_list(
                root,
                level1_prefabs::SCAFFOLDING_BACKGROUND,
                images,
                false,
            ),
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
            truck_odd: level1_prefabs::TRUCK_ODD
                .first()
                .map(|&d| load_piece(root, d, images, false)),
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
    pub grenade: Handle<Image>,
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

impl HudSprites {
    pub fn refresh(&mut self, root: &Path, images: &mut Assets<Image>, def: &bro_defs::BroDef) {
        self.avatar = images.add(load_image(root, def.avatar, false));
        self.fire_avatar_1 = load_avatar_variant(root, images, def.id, "fire1", &self.avatar);
        self.fire_avatar_2 = load_avatar_variant(root, images, def.id, "fire2", &self.avatar);
        self.dead_avatar = images.add(load_image(root, def.dead_avatar, false));
        self.grenade = images.add(load_image(root, def.icon, false));
    }

    pub fn load(root: &Path, images: &mut Assets<Image>, def: &bro_defs::BroDef) -> Self {
        let avatar = images.add(load_image(root, def.avatar, false));
        let fire_avatar_1 = load_avatar_variant(root, images, def.id, "fire1", &avatar);
        let fire_avatar_2 = load_avatar_variant(root, images, def.id, "fire2", &avatar);
        Self {
            avatar,
            fire_avatar_1,
            fire_avatar_2,
            dead_avatar: images.add(load_image(root, def.dead_avatar, false)),
            grenade: images.add(load_image(root, def.icon, false)),
            lives: (0..10)
                .map(|d| {
                    images.add(load_image(
                        root,
                        &format!("props/hud_lives_{d}.rgba"),
                        false,
                    ))
                })
                .collect(),
            white: images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false)),
        }
    }
}

/// Active hero sprite sheets (loaded from the selected `BroDef`) and shared
/// friendly bullet / P1 bubble textures.
#[derive(Resource, Clone)]
pub struct PlayerSprites {
    pub body: Handle<Image>,
    pub gun: Handle<Image>,
    pub projectile: Option<Handle<Image>>,
    pub special: Option<Handle<Image>>,
    pub indicator: Handle<Image>,
    pub grenade: Handle<Image>,
}

impl PlayerSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>, def: &bro_defs::BroDef) -> Self {
        Self {
            body: images.add(load_image(root, def.body, false)),
            gun: images.add(load_image(
                root,
                def.gun.unwrap_or("bros/0_gun.rgba"),
                false,
            )),
            projectile: def
                .projectile
                .sprite
                .map(|rel| images.add(load_image(root, rel, false))),
            special: def
                .special
                .sprite
                .map(|rel| images.add(load_image(root, rel, false))),
            indicator: images.add(load_image(root, "props/p1_bubble.rgba", false)),
            grenade: images.add(load_image(root, "proj/grenade.rgba", false)),
        }
    }
}

#[cfg(test)]
mod tests {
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
        let sticky = by_id(43).unwrap().projectile;
        assert_eq!(sticky.class, "GrenadeStickyPrimary");
        assert_eq!(sticky.gravity, 600.0);
        assert!((sticky.bounce_y - 0.5).abs() < 1e-3);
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
        assert_eq!(by_id(2).unwrap().special.class, "GrenadeCluster");
        assert_eq!(by_id(2).unwrap().special.range, 35.0);
        assert_eq!(by_id(24).unwrap().special.class, "GrenadeMolotov");
        assert_eq!(by_id(24).unwrap().special.range, 64.0);
        assert_eq!(by_id(25).unwrap().special.class, "GrenadeSticky");
        assert_eq!(by_id(39).unwrap().special.class, "GrenadeTearGas");
        assert_eq!(by_id(4).unwrap().special.class, "FlashBang");
        assert_eq!(by_id(9).unwrap().special.class, "GrenadeHologram");
        assert_eq!(by_id(8).unwrap().special.class, "None");
        let xebro_s = by_id(35).unwrap().special;
        assert_eq!(xebro_s.class, "Chakram");
        assert_eq!(xebro_s.damage, 6);
        assert!(xebro_s.sprite.is_some());
    }
}
