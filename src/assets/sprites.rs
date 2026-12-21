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
    let path = root.join(rel);
    match read_rgba_file(&path) {
        Ok((w, h, pixels)) => images.add(rgba_to_image(w, h, pixels)),
        Err(err) => {
            #[cfg(test)]
            {
                let _ = err;
                // Headless CI fallback when Broforce.app assets are not extracted on disk.
                images.add(rgba_to_image(16, 16, vec![255; 16 * 16 * 4]))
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

fn load_char_frames(root: &Path, prefix: &str, images: &mut Assets<Image>) -> CharacterFrames {
    CharacterFrames {
        idle: load_handle(root, &format!("{prefix}_idle.rgba"), images),
        run_a: load_handle(root, &format!("{prefix}_run_a.rgba"), images),
        run_b: load_handle(root, &format!("{prefix}_run_b.rgba"), images),
        jump: load_handle(root, &format!("{prefix}_jump.rgba"), images),
        climb: load_handle(root, &format!("{prefix}_climb.rgba"), images),
    }
}

/// Handle bank for all game textures, loaded exclusively from `assets/local/`.
#[derive(Resource, Clone)]
pub struct GameSprites {
    pub env: EnvironmentSprites,
    pub vfx: VfxSprites,
    pub anim: AnimationBank,
    pub tile_spikes: Handle<Image>,

    // Crew idle handles (48 bros)
    pub rifle: Handle<Image>,
    pub launcher: Handle<Image>,
    pub shotgun: Handle<Image>,
    pub flamethrower: Handle<Image>,
    pub smg: Handle<Image>,
    pub flashbang: Handle<Image>,
    pub macbrover: Handle<Image>,
    pub katana: Handle<Image>,
    pub dredd: Handle<Image>,
    pub bib: Handle<Image>,
    pub snake: Handle<Image>,
    pub brominator: Handle<Image>,
    pub robocop: Handle<Image>,
    pub indy: Handle<Image>,
    pub ash: Handle<Image>,
    pub anderbro: Handle<Image>,
    pub boondock: Handle<Image>,
    pub brochete: Handle<Image>,
    pub bronan: Handle<Image>,
    pub brode: Handle<Image>,
    pub dbs7: Handle<Image>,
    pub brodator: Handle<Image>,
    pub brocketeer: Handle<Image>,
    pub broheart: Handle<Image>,
    pub brofessional: Handle<Image>,
    pub broden2: Handle<Image>,
    pub brolander: Handle<Image>,
    pub dirtybrory: Handle<Image>,
    pub tankbro: Handle<Image>,
    pub brolee: Handle<Image>,
    pub xebro: Handle<Image>,
    pub demolitionbro: Handle<Image>,
    pub burtbrommer: Handle<Image>,
    pub sethbrondle: Handle<Image>,
    pub broffy: Handle<Image>,
    pub desperabro: Handle<Image>,
    pub broneyross: Handle<Image>,
    pub leebroxmas: Handle<Image>,
    pub bronnarjensen: Handle<Image>,
    pub brocaesar: Handle<Image>,
    pub broctordeath: Handle<Image>,
    pub tollbroad: Handle<Image>,
    pub trentbroser: Handle<Image>,
    pub rc_car: Handle<Image>,
    pub tile_ice: Handle<Image>,
    pub chakram: Handle<Image>,
    pub falling_tank: Handle<Image>,
    pub ripbro: Handle<Image>,
    pub timebro: Handle<Image>,
    pub broniversal: Handle<Image>,
    pub broddock: Handle<Image>,
    pub cherry: Handle<Image>,
    pub bromax: Handle<Image>,
    pub beacon: Handle<Image>,

    // Enemies & Bosses
    pub enemy_grunt: Handle<Image>,
    pub enemy_bomber: Handle<Image>,
    pub enemy_heavy: Handle<Image>,
    pub enemy_grenadier: Handle<Image>,
    pub enemy_spotter: Handle<Image>,
    pub enemy_turret: Handle<Image>,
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
    pub muzzle_flash: Handle<Image>,
    pub explosion_core: Handle<Image>,
    pub particle_square: Handle<Image>,

    // Parallax backdrops
    pub bg_sky: Handle<Image>,
    pub bg_mountains: Handle<Image>,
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
            load_handle(root, &format!("env/grass_{m}.rgba"), images)
        }),
        dirt_tiles: std::array::from_fn(|m| {
            load_handle(root, &format!("env/dirt_{m}.rgba"), images)
        }),
        dirt_inner: std::array::from_fn(|v| {
            load_handle(root, &format!("env/dirt_inner_{v}.rgba"), images)
        }),
        stone_tiles: std::array::from_fn(|m| {
            load_handle(root, &format!("env/stone_{m}.rgba"), images)
        }),
        wood_bridge: load_handle(root, "env/wood_bridge.rgba", images),
        wood_crate: load_handle(root, "env/wood_crate.rgba", images),
        dirt_cracked: load_handle(root, "env/dirt_cracked.rgba", images),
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
        bush: load_handle(root, "env/bush.rgba", images),
        vine_short: load_handle(root, "env/vine_short.rgba", images),
        vine_long: load_handle(root, "env/vine_long.rgba", images),
        bg_drums: load_handle(root, "env/bg_drums.rgba", images),
        bg_crate: load_handle(root, "env/bg_crate.rgba", images),
        outpost_banner: load_handle(root, "env/outpost_banner.rgba", images),
        spawn_truck: load_handle(root, "env/spawn_truck.rgba", images),
    };

    let blood_decal = load_handle(root, "vfx/decal_blood.rgba", images);
    let vfx = VfxSprites {
        smoke_cloud: [
            load_handle(root, "vfx/smoke_0.rgba", images),
            load_handle(root, "vfx/smoke_1.rgba", images),
        ],
        fire_ball: [
            load_handle(root, "vfx/fireball_0.rgba", images),
            load_handle(root, "vfx/fireball_1.rgba", images),
        ],
        blast_ring: load_handle(root, "vfx/ring_0.rgba", images),
        debris_plank: load_handle(root, "vfx/debris_wood.rgba", images),
        debris_chunk: load_handle(root, "vfx/debris_dirt.rgba", images),
        blood_splatter: [blood_decal.clone(), blood_decal.clone(), blood_decal],
        scorch_mark: load_handle(root, "vfx/decal_scorch.rgba", images),
        bubble_alert: load_handle(root, "vfx/bubble_alert.rgba", images),
        bubble_question: load_handle(root, "vfx/bubble_question.rgba", images),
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

    GameSprites {
        rifle: anim.bros[0].idle.clone(),
        launcher: anim.bros[1].idle.clone(),
        flamethrower: anim.bros[2].idle.clone(),
        shotgun: anim.bros[3].idle.clone(),
        smg: anim.bros[4].idle.clone(),
        macbrover: anim.bros[5].idle.clone(),
        katana: anim.bros[6].idle.clone(),
        dredd: anim.bros[7].idle.clone(),
        bib: anim.bros[8].idle.clone(),
        snake: anim.bros[9].idle.clone(),
        brominator: anim.bros[10].idle.clone(),
        robocop: anim.bros[11].idle.clone(),
        indy: anim.bros[12].idle.clone(),
        ash: anim.bros[13].idle.clone(),
        anderbro: anim.bros[14].idle.clone(),
        boondock: anim.bros[15].idle.clone(),
        brochete: anim.bros[16].idle.clone(),
        bronan: anim.bros[17].idle.clone(),
        ripbro: anim.bros[18].idle.clone(),
        timebro: anim.bros[19].idle.clone(),
        broniversal: anim.bros[20].idle.clone(),
        broddock: anim.bros[21].idle.clone(),
        cherry: anim.bros[22].idle.clone(),
        bromax: anim.bros[23].idle.clone(),
        brode: anim.bros[24].idle.clone(),
        dbs7: anim.bros[25].idle.clone(),
        brodator: anim.bros[26].idle.clone(),
        brocketeer: anim.bros[27].idle.clone(),
        broheart: anim.bros[28].idle.clone(),
        brofessional: anim.bros[29].idle.clone(),
        broden2: anim.bros[30].idle.clone(),
        brolander: anim.bros[31].idle.clone(),
        dirtybrory: anim.bros[32].idle.clone(),
        tankbro: anim.bros[33].idle.clone(),
        brolee: anim.bros[34].idle.clone(),
        xebro: anim.bros[35].idle.clone(),
        demolitionbro: anim.bros[36].idle.clone(),
        burtbrommer: anim.bros[37].idle.clone(),
        sethbrondle: anim.bros[38].idle.clone(),
        broffy: anim.bros[39].idle.clone(),
        desperabro: anim.bros[40].idle.clone(),
        broneyross: anim.bros[41].idle.clone(),
        leebroxmas: anim.bros[42].idle.clone(),
        bronnarjensen: anim.bros[43].idle.clone(),
        brocaesar: anim.bros[44].idle.clone(),
        broctordeath: anim.bros[45].idle.clone(),
        tollbroad: anim.bros[46].idle.clone(),
        trentbroser: anim.bros[47].idle.clone(),

        enemy_grunt: anim.enemy_grunt.idle.clone(),
        enemy_bomber: anim.enemy_bomber.idle.clone(),
        enemy_heavy: anim.enemy_heavy.idle.clone(),
        enemy_grenadier: anim.enemy_grenadier.idle.clone(),
        enemy_spotter: anim.enemy_spotter.idle.clone(),
        enemy_turret: anim.enemy_turret.idle.clone(),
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
        muzzle_flash: load_handle(root, "proj/muzzle_flash.rgba", images),
        explosion_core: load_handle(root, "proj/explosion_core.rgba", images),
        particle_square: load_handle(root, "proj/particle_square.rgba", images),
        rc_car: load_handle(root, "proj/rc_car.rgba", images),
        chakram: load_handle(root, "proj/chakram.rgba", images),
        falling_tank: load_handle(root, "proj/falling_tank.rgba", images),

        bg_sky: load_handle(root, "env/bg_sky.rgba", images),
        bg_mountains: load_handle(root, "env/bg_mountains.rgba", images),
        bg_trees: load_handle(root, "env/bg_trees.rgba", images),
    }
}
