use std::fs;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::assets::animation::{AnimationBank, CharacterFrames};
use crate::assets::environment::EnvironmentSprites;
use crate::assets::vfx::VfxSprites;

const BRGA_MAGIC: &[u8; 4] = b"BRGA";

/// Resolves the gitignored `assets/local/` directory extracted from the user's Broforce.app.
pub fn local_assets_dir() -> PathBuf {
    let cwd_dir = PathBuf::from("assets/local");
    if cwd_dir.exists() {
        return cwd_dir;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/local")
}

/// Reads a `BRGA` raw RGBA sprite file (`4-byte magic + u32 width + u32 height + RGBA pixels`).
pub fn read_rgba_file(path: &Path) -> Result<(usize, usize, Vec<u8>), String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() < 12 || &bytes[0..4] != BRGA_MAGIC {
        return Err(format!("invalid BRGA header in {}", path.display()));
    }
    let w = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let h = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let expected = 12 + w * h * 4;
    if bytes.len() != expected {
        return Err(format!(
            "corrupt BRGA size in {}: got {}, expected {}",
            path.display(),
            bytes.len(),
            expected
        ));
    }
    Ok((w, h, bytes[12..].to_vec()))
}

fn rgba_to_image(w: usize, h: usize, pixels: Vec<u8>) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::nearest();
    img
}

fn load_handle(root: &Path, rel: &str, images: &mut Assets<Image>) -> Handle<Image> {
    images.add(load_image(root, rel))
}

fn load_image(root: &Path, rel: &str) -> Image {
    let path = root.join(rel);
    match read_rgba_file(&path) {
        Ok((w, h, pixels)) => rgba_to_image(w, h, pixels),
        Err(err) => {
            #[cfg(test)]
            {
                let _ = err;
                // Headless CI fallback when Broforce.app assets are not extracted on disk.
                rgba_to_image(16, 16, vec![255; 16 * 16 * 4])
            }
            #[cfg(not(test))]
            {
                panic!(
                    "Missing extracted Broforce asset at {}: {}\n\
                     Please install Broforce.app in /Applications and run:\n\
                     \n    make extract-assets\n",
                    path.display(),
                    err
                );
            }
        }
    }
}

// Undo the local exporter's 1.14 soil brightness multiplier once. The green
// grass overlay was composited afterwards, so it must retain its own palette.
fn load_soil(root: &Path, rel: &str, images: &mut Assets<Image>) -> Handle<Image> {
    let mut tile = load_image(root, rel);
    for pixel in tile.data.as_mut().unwrap().as_chunks_mut::<4>().0 {
        if pixel[0] >= pixel[1] {
            for channel in &mut pixel[..3] {
                *channel = (u16::from(*channel) * 100).div_ceil(114) as u8;
            }
        }
    }
    images.add(tile)
}

fn load_char_frames(root: &Path, prefix: &str, images: &mut Assets<Image>) -> CharacterFrames {
    CharacterFrames {
        idle: load_handle(root, &format!("{prefix}_idle.rgba"), images),
        run: [
            load_handle(root, &format!("{prefix}_run_0.rgba"), images),
            load_handle(root, &format!("{prefix}_run_1.rgba"), images),
            load_handle(root, &format!("{prefix}_run_2.rgba"), images),
            load_handle(root, &format!("{prefix}_run_3.rgba"), images),
        ],
        jump: load_handle(root, &format!("{prefix}_jump.rgba"), images),
        climb: load_handle(root, &format!("{prefix}_climb.rgba"), images),
        gun_idle: load_handle(root, &format!("{prefix}_gun_idle.rgba"), images),
        gun_fire: [
            load_handle(root, &format!("{prefix}_gun_fire_0.rgba"), images),
            load_handle(root, &format!("{prefix}_gun_fire_1.rgba"), images),
            load_handle(root, &format!("{prefix}_gun_fire_2.rgba"), images),
        ],
    }
}

/// Handle bank for all game textures, loaded exclusively from `assets/local/`.
#[derive(Resource, Clone)]
pub struct GameSprites {
    pub env: EnvironmentSprites,
    pub vfx: VfxSprites,
    pub anim: AnimationBank,
    pub tile_spikes: Handle<Image>,
    pub tile_ice: Handle<Image>,

    // Special weapon / decoy / boss handles
    pub flashbang: Handle<Image>,
    pub snake: Handle<Image>,
    pub rc_car: Handle<Image>,
    pub chakram: Handle<Image>,
    pub falling_tank: Handle<Image>,
    pub beacon: Handle<Image>,

    // Bosses & Rooftop PureEvil
    pub boss_apc_armored: Handle<Image>,
    pub boss_apc_exposed: Handle<Image>,
    pub boss_sky_armored: Handle<Image>,
    pub boss_sky_exposed: Handle<Image>,
    pub boss_telegraph: Handle<Image>,
    pub enemy_grenade: Handle<Image>,
    pub pure_evil_idle: Handle<Image>,
    pub pure_evil_taunt: Handle<Image>,

    // Props
    pub barrel: Handle<Image>,
    pub barrel_lit: Handle<Image>,
    pub generator_active: Handle<Image>,
    pub generator_broken: Handle<Image>,
    pub cage_closed: Handle<Image>,
    pub cage_broken: Handle<Image>,
    pub flag_down: Handle<Image>,
    pub flag_up: Handle<Image>,
    pub helicopter: Handle<Image>,
    pub rotor: Handle<Image>,
    pub rope_ladder: Handle<Image>,

    // Projectiles & FX
    pub bullet: Handle<Image>,
    pub pellet: Handle<Image>,
    pub slug: Handle<Image>,
    pub plasma: Handle<Image>,
    pub acid: Handle<Image>,
    pub enemy_bullet: Handle<Image>,
    pub rocket: Handle<Image>,
    pub grenade: Handle<Image>,
    pub fire_grenade: Handle<Image>,
    pub flame: Handle<Image>,
    pub tnt: Handle<Image>,
    pub turkey: Handle<Image>,
    pub knife: Handle<Image>,
    pub machete: Handle<Image>,
    pub bomerang: Handle<Image>,
    pub shockwave: Handle<Image>,
    pub slash: Handle<Image>,
    pub particle_square: Handle<Image>,

    // Parallax backdrops
    pub bg_sky: Handle<Image>,
    pub bg_mountains: Handle<Image>,
    pub bg_hills: Handle<Image>,
    pub bg_trees: Handle<Image>,
}

/// Minimal RGBA canvas used exclusively by the bitmap HUD / menu renderer (`src/hud.rs`).
pub(crate) struct Canvas {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    pub(crate) fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            pixels: vec![0; w * h * 4],
        }
    }

    pub(crate) fn set(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        if x < self.w && y < self.h {
            let idx = (y * self.w + x) * 4;
            self.pixels[idx..idx + 4].copy_from_slice(&rgba);
        }
    }

    pub(crate) fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, rgba: [u8; 4]) {
        for py in y..(y + h).min(self.h) {
            for px in x..(x + w).min(self.w) {
                self.set(px, py, rgba);
            }
        }
    }

    pub(crate) fn into_image(self) -> Image {
        rgba_to_image(self.w, self.h, self.pixels)
    }
}

/// Loads all 452 extracted Broforce textures from `assets/local/`.
pub fn load_all_sprites(root: &Path, images: &mut Assets<Image>) -> GameSprites {
    let env = EnvironmentSprites {
        grass_tiles: std::array::from_fn(|m| {
            load_soil(root, &format!("env/grass_{m}.rgba"), images)
        }),
        dirt_tiles: std::array::from_fn(|m| load_soil(root, &format!("env/dirt_{m}.rgba"), images)),
        dirt_inner: std::array::from_fn(|v| {
            load_soil(root, &format!("env/dirt_inner_{v}.rgba"), images)
        }),
        stone_tiles: std::array::from_fn(|m| {
            load_handle(root, &format!("env/stone_{m}.rgba"), images)
        }),
        wood_bridge: load_handle(root, "env/wood_bridge.rgba", images),
        wood_bridge_rail: load_handle(root, "env/wood_bridge_rail.rgba", images),
        wood_crate: load_handle(root, "env/wood_crate.rgba", images),
        dirt_cracked: load_soil(root, "env/dirt_cracked.rgba", images),
        stone_cracked: load_handle(root, "env/stone_cracked.rgba", images),
        wood_cracked: load_handle(root, "env/wood_cracked.rgba", images),
        bedrock: load_handle(root, "env/bedrock.rgba", images),
        ladder: load_handle(root, "env/ladder.rgba", images),
        backwall_earth: [
            load_handle(root, "env/backwall_earth_0.rgba", images),
            load_handle(root, "env/backwall_earth_1.rgba", images),
        ],
        backwall_bunker: [
            load_handle(root, "env/backwall_bunker_0.rgba", images),
            load_handle(root, "env/backwall_bunker_1.rgba", images),
        ],
        backwall_window: load_handle(root, "env/backwall_window.rgba", images),
        palm_tall: load_handle(root, "env/palm_tall.rgba", images),
        palm_short: load_handle(root, "env/palm_short.rgba", images),
        palm_burnt: load_handle(root, "env/palm_burnt.rgba", images),
        bush: load_handle(root, "env/bush.rgba", images),
        bush_damaged: load_handle(root, "env/bush_damaged.rgba", images),
        vine_short: load_handle(root, "env/vine_short.rgba", images),
        vine_long: load_handle(root, "env/vine_long.rgba", images),
        bg_drums: load_handle(root, "env/bg_drums.rgba", images),
        bg_crate: load_handle(root, "env/bg_crate.rgba", images),
        outpost_banner: load_handle(root, "env/outpost_banner.rgba", images),
        sign_post: load_handle(root, "env/sign_post.rgba", images),
        skull_spike: load_handle(root, "env/skull_spike.rgba", images),
        spawn_truck: load_handle(root, "env/spawn_truck.rgba", images),
        spawn_truck_wrecked: load_handle(root, "env/spawn_truck_wrecked.rgba", images),
    };

    let vfx = VfxSprites {
        smoke_cloud: std::array::from_fn(|i| {
            load_handle(root, &format!("vfx/smoke_{i}.rgba"), images)
        }),
        fire_ball: std::array::from_fn(|i| {
            load_handle(root, &format!("vfx/fireball_{i}.rgba"), images)
        }),
        blast_flash: load_handle(root, "vfx/blast_flash.rgba", images),
        blast_ring: load_handle(root, "vfx/ring_0.rgba", images),
        spark_fire: load_handle(root, "vfx/spark_fire.rgba", images),
        shrapnel_dirt: load_handle(root, "vfx/shrapnel_dirt.rgba", images),
        shrapnel_grass: load_handle(root, "vfx/shrapnel_grass.rgba", images),
        shrapnel_wood: [
            load_handle(root, "vfx/shrapnel_wood_0.rgba", images),
            load_handle(root, "vfx/shrapnel_wood_1.rgba", images),
        ],
        shrapnel_stone: load_handle(root, "vfx/shrapnel_stone.rgba", images),
        shrapnel_metal: load_handle(root, "vfx/shrapnel_metal.rgba", images),
        leaf_bit: load_handle(root, "vfx/leaf_bit.rgba", images),
        shell_casing: load_handle(root, "vfx/shell_casing.rgba", images),
        blood_drop: load_handle(root, "vfx/blood_drop.rgba", images),
        gibs: [
            load_handle(root, "vfx/gib_head.rgba", images),
            load_handle(root, "vfx/gib_torso.rgba", images),
            load_handle(root, "vfx/gib_arm.rgba", images),
            load_handle(root, "vfx/gib_leg.rgba", images),
        ],
        blood_splatter: [
            load_handle(root, "vfx/decal_blood_0.rgba", images),
            load_handle(root, "vfx/decal_blood_1.rgba", images),
            load_handle(root, "vfx/decal_blood_2.rgba", images),
        ],
        scorch_mark: load_handle(root, "vfx/decal_scorch.rgba", images),
        bubble_alert: load_handle(root, "vfx/bubble_alert.rgba", images),
        bubble_question: load_handle(root, "vfx/bubble_question.rgba", images),
        bubble_p1: load_handle(root, "vfx/bubble_p1.rgba", images),
    };

    let bros = std::array::from_fn(|i| load_char_frames(root, &format!("bros/{i}"), images));
    let anim = AnimationBank {
        bros,
        enemy_grunt: load_char_frames(root, "enemies/grunt", images),
        enemy_bomber: load_char_frames(root, "enemies/bomber", images),
        enemy_heavy: load_char_frames(root, "enemies/heavy", images),
        enemy_grenadier: load_char_frames(root, "enemies/grenadier", images),
        enemy_spotter: load_char_frames(root, "enemies/spotter", images),
        enemy_turret: load_char_frames(root, "enemies/turret", images),
    };

    // The local mountain strip includes pale treetops behind the blue hills.
    // Separate them once so the two depths can move independently.
    let bg_mountains = load_image(root, "env/bg_mountains.rgba");
    let mut hills = bg_mountains.clone();
    for pixel in hills.data.as_mut().unwrap().as_chunks_mut::<4>().0 {
        if pixel[1] > 160 {
            pixel[3] = 0;
        }
    }

    GameSprites {
        snake: anim.bros[9].idle.clone(),
        boss_apc_armored: load_handle(root, "props/boss_apc_armored.rgba", images),
        boss_apc_exposed: load_handle(root, "props/boss_apc_exposed.rgba", images),
        boss_sky_armored: load_handle(root, "props/boss_sky_armored.rgba", images),
        boss_sky_exposed: load_handle(root, "props/boss_sky_exposed.rgba", images),
        boss_telegraph: load_handle(root, "props/boss_telegraph.rgba", images),
        enemy_grenade: load_handle(root, "proj/enemy_grenade.rgba", images),
        pure_evil_idle: load_handle(root, "enemies/pure_evil_idle.rgba", images),
        pure_evil_taunt: load_handle(root, "enemies/pure_evil_taunt.rgba", images),

        env,
        vfx,
        anim,
        tile_spikes: load_handle(root, "env/tile_spikes.rgba", images),
        tile_ice: load_handle(root, "env/tile_ice.rgba", images),

        barrel: load_handle(root, "props/barrel.rgba", images),
        barrel_lit: load_handle(root, "props/barrel_lit.rgba", images),
        generator_active: load_handle(root, "props/generator_active.rgba", images),
        generator_broken: load_handle(root, "props/generator_broken.rgba", images),
        cage_closed: load_handle(root, "props/cage_closed.rgba", images),
        cage_broken: load_handle(root, "props/cage_broken.rgba", images),
        flag_down: load_handle(root, "props/flag_down.rgba", images),
        flag_up: load_handle(root, "props/flag_up.rgba", images),
        helicopter: load_handle(root, "props/helicopter.rgba", images),
        rotor: load_handle(root, "props/rotor.rgba", images),
        rope_ladder: load_handle(root, "props/rope_ladder.rgba", images),

        bullet: load_handle(root, "proj/bullet.rgba", images),
        pellet: load_handle(root, "proj/pellet.rgba", images),
        slug: load_handle(root, "proj/slug.rgba", images),
        plasma: load_handle(root, "proj/plasma.rgba", images),
        acid: load_handle(root, "proj/acid.rgba", images),
        enemy_bullet: load_handle(root, "proj/enemy_bullet.rgba", images),
        rocket: load_handle(root, "proj/rocket.rgba", images),
        grenade: load_handle(root, "proj/grenade.rgba", images),
        flashbang: load_handle(root, "proj/grenade.rgba", images),
        fire_grenade: load_handle(root, "proj/fire_grenade.rgba", images),
        flame: load_handle(root, "proj/flame.rgba", images),
        tnt: load_handle(root, "proj/tnt.rgba", images),
        turkey: load_handle(root, "proj/turkey.rgba", images),
        knife: load_handle(root, "proj/knife.rgba", images),
        machete: load_handle(root, "proj/machete.rgba", images),
        bomerang: load_handle(root, "proj/bomerang.rgba", images),
        shockwave: load_handle(root, "proj/shockwave.rgba", images),
        beacon: load_handle(root, "proj/beacon.rgba", images),
        slash: load_handle(root, "proj/slash.rgba", images),
        particle_square: load_handle(root, "proj/particle_square.rgba", images),
        rc_car: load_handle(root, "proj/rc_car.rgba", images),
        chakram: load_handle(root, "proj/chakram.rgba", images),
        falling_tank: load_handle(root, "proj/falling_tank.rgba", images),

        bg_sky: load_handle(root, "env/bg_sky.rgba", images),
        bg_mountains: images.add(bg_mountains),
        bg_hills: images.add(hills),
        bg_trees: load_handle(root, "env/bg_trees.rgba", images),
    }
}
