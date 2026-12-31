use std::path::Path;

use bevy::prelude::*;

use crate::assets::{read_rgba_file, rgba_to_image};

#[derive(Resource, Clone, Default)]
pub struct VfxSprites {
    pub explosion_large: Handle<Image>,
    pub explosion_small: Handle<Image>,
    pub smoke: Handle<Image>,
    pub blood_explode: Handle<Image>,
    pub blood_drop: Handle<Image>,
    pub blood_drop_green: Handle<Image>,
    pub blood_gush: [Handle<Image>; 3],
    pub blood_glob: [Handle<Image>; 3],
    pub blood_splash: [Handle<Image>; 2],
    pub blood_splat: Handle<Image>,
    pub flesh_bit: Handle<Image>,
    pub flesh_bit_1: Handle<Image>,
    pub flesh_bit_2: Handle<Image>,
    pub flesh_bit_med: Handle<Image>,
    pub dirt_shrapnel: Handle<Image>,
    pub dirt_bit_1: Handle<Image>,
    pub dirt_bit_2: Handle<Image>,
    pub dirt_bit_dot: Handle<Image>,
    pub grass_shrapnel: Handle<Image>,
    pub bits: Handle<Image>,
    pub wood_shrapnel: Handle<Image>,
    pub metal_shrapnel: Handle<Image>,
    pub boulder_gibs: Handle<Image>,
    pub flame_puff: Handle<Image>,
    pub body_flames: [Handle<Image>; 3],
    pub flame_wall_puffs: [Handle<Image>; 3],
    pub plume_puff: Handle<Image>,
    pub foot_poofs: [Handle<Image>; 3],
    pub jump_poof: Handle<Image>,
    pub land_poof: Handle<Image>,
    pub dash_poof: Handle<Image>,
    pub air_dash_poof: Handle<Image>,
    pub spark_particle: Handle<Image>,
    pub spark_fire_1: Handle<Image>,
    pub spark_fire_2: Handle<Image>,
    pub noisy_beam: Handle<Image>,
    pub noisy_ball: Handle<Image>,
    pub flame_blue: Handle<Image>,
    pub spark_blue_1: Handle<Image>,
    pub spark_blue_2: Handle<Image>,
    pub shell_casing: Handle<Image>,
    pub grenade_glow: Handle<Image>,
    pub flashbang_glow: Handle<Image>,
    pub flashbang_puff: Handle<Image>,
    pub undead_puff: Handle<Image>,
    pub magic: Handle<Image>,
    pub slime_trail: [Handle<Image>; 2],
    pub back_flames: [Handle<Image>; 4],
    pub slime_pop: Handle<Image>,
    pub slime_blast: Handle<Image>,
    pub slime_covers: [Handle<Image>; 2],
    pub slime_bite: Handle<Image>,
    pub puff_ring: Handle<Image>,
    pub puff_disappear: Handle<Image>,
    pub hologram_bg: Handle<Image>,
    pub red_warning: Handle<Image>,
    pub red_warning_diamond: Handle<Image>,
    pub brobocop_targeting: Handle<Image>,
    pub revive_blast: Handle<Image>,
    pub demolition_freeze_puff: Handle<Image>,
    pub electric_shocks: [Handle<Image>; 3],
    pub white_flash: Handle<Image>,
    /// The light one and the dark one.
    pub tear_gas: [Handle<Image>; 2],
    pub targetting_wave: Handle<Image>,
    pub puff: Handle<Image>,
    pub puff_large: Handle<Image>,
    pub muzzle_flash: Handle<Image>,
    pub exclamation: Handle<Image>,
    pub question: Handle<Image>,
}

impl VfxSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let load = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(err) => {
                    error!(%err);
                    images.add(rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false))
                }
            }
        };
        let flesh_bit = load("vfx/flesh_bit.rgba", images);
        let load_opt =
            |rel: &str, images: &mut Assets<Image>, fallback: &Handle<Image>| -> Handle<Image> {
                let path = root.join(rel);
                match read_rgba_file(&path) {
                    Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                    Err(_) => fallback.clone(),
                }
            };
        let dirt_shrapnel = load("vfx/dirt_shrapnel.rgba", images);
        let explosion_small = load("vfx/explosion_small.rgba", images);
        let flame_puff = load_opt("vfx/flame_puff.rgba", images, &explosion_small);
        Self {
            explosion_large: load("vfx/explosion_large.rgba", images),
            explosion_small: explosion_small.clone(),
            smoke: load("vfx/smoke.rgba", images),
            blood_explode: load("vfx/blood_explode.rgba", images),
            blood_drop: load("vfx/blood_drop.rgba", images),
            blood_drop_green: load("vfx/blood_drop_green.rgba", images),
            blood_gush: [1, 2, 3].map(|n| load(&format!("vfx/blood_gush_{n}.rgba"), images)),
            blood_glob: [1, 2, 3].map(|n| load(&format!("vfx/blood_glob_{n}.rgba"), images)),
            blood_splash: [1, 2].map(|n| load(&format!("vfx/blood_splash_{n}.rgba"), images)),
            blood_splat: load("vfx/blood_splat.rgba", images),
            flesh_bit_1: load_opt("vfx/flesh_bit_1.rgba", images, &flesh_bit),
            flesh_bit_2: load_opt("vfx/flesh_bit_2.rgba", images, &flesh_bit),
            flesh_bit_med: load_opt("vfx/flesh_bit_med.rgba", images, &flesh_bit),
            flesh_bit,
            boulder_gibs: load_opt("vfx/boulder_gibs.rgba", images, &dirt_shrapnel),
            shell_casing: load_opt("vfx/shell_casing.rgba", images, &dirt_shrapnel),
            grenade_glow: load_opt("vfx/grenade_glow.rgba", images, &explosion_small),
            flashbang_glow: load_opt("vfx/flashbang_glow.rgba", images, &explosion_small),
            flashbang_puff: load_opt("vfx/flashbang_puff.rgba", images, &explosion_small),
            undead_puff: load_opt(
                "biomes/enemies/undead_revive_puff.rgba",
                images,
                &explosion_small,
            ),
            magic: load_opt("biomes/enemies/summon_magic.rgba", images, &explosion_small),
            slime_trail: [1, 2].map(|i| {
                let path = format!("biomes/enemies/slime_trail_{i}.rgba");
                load_opt(&path, images, &explosion_small)
            }),
            back_flames: [1, 2, 3, 4].map(|i| {
                let path = format!("biomes/enemies/back_flame_{i}.rgba");
                load_opt(&path, images, &explosion_small)
            }),
            slime_pop: load_opt("biomes/enemies/slime_pop.rgba", images, &explosion_small),
            slime_blast: load("biomes/enemies/slime_blast.rgba", images),
            slime_covers: ["cover", "cover_side"].map(|name| {
                let path = format!("biomes/enemies/slime_{name}.rgba");
                load(&path, images)
            }),
            slime_bite: load("biomes/enemies/slime_bite.rgba", images),
            puff_ring: load_opt(
                "biomes/interactive/puff_ring.rgba",
                images,
                &explosion_small,
            ),
            puff_disappear: load("biomes/interactive/puff_disappear.rgba", images),
            hologram_bg: load_opt("vfx/hologram_bg.rgba", images, &explosion_small),
            red_warning: load_opt("vfx/red_warning.rgba", images, &explosion_small),
            red_warning_diamond: load("vfx/red_warning_diamond.rgba", images),
            dirt_bit_1: load_opt("vfx/dirt_bit_1.rgba", images, &dirt_shrapnel),
            dirt_bit_2: load_opt("vfx/dirt_bit_2.rgba", images, &dirt_shrapnel),
            dirt_bit_dot: load_opt("vfx/dirt_bit_dot.rgba", images, &dirt_shrapnel),
            dirt_shrapnel,
            grass_shrapnel: load("vfx/grass_shrapnel.rgba", images),
            bits: load("decor/bits.rgba", images),
            wood_shrapnel: load("vfx/wood_shrapnel.rgba", images),
            metal_shrapnel: load_opt("vfx/metal_shrapnel.rgba", images, &explosion_small),
            flame_wall_puffs: [
                load_opt("vfx/flame_wall_1.rgba", images, &flame_puff),
                load_opt("vfx/flame_wall_2.rgba", images, &flame_puff),
                load_opt("vfx/flame_wall_3.rgba", images, &flame_puff),
            ],
            body_flames: [
                "vfx/body_flame_1.rgba",
                "vfx/body_flame_2.rgba",
                "vfx/body_flame_3.rgba",
            ]
            .map(|path| load_opt(path, images, &flame_puff)),
            flame_puff,
            plume_puff: load_opt("vfx/plume_puff.rgba", images, &explosion_small),
            foot_poofs: [
                load("vfx/foot_poof_1.rgba", images),
                load("vfx/foot_poof_2.rgba", images),
                load("vfx/foot_poof_3.rgba", images),
            ],
            jump_poof: load("vfx/jump_poof.rgba", images),
            land_poof: load("vfx/land_poof.rgba", images),
            dash_poof: load("vfx/dash_poof.rgba", images),
            air_dash_poof: load("vfx/air_dash_poof.rgba", images),
            spark_particle: load_opt("vfx/spark_particle.rgba", images, &explosion_small),
            spark_fire_1: load_opt("vfx/spark_fire_1.rgba", images, &explosion_small),
            spark_fire_2: load_opt("vfx/spark_fire_2.rgba", images, &explosion_small),
            noisy_beam: load_opt("vfx/noisy_beam.rgba", images, &explosion_small),
            noisy_ball: load_opt("vfx/noisy_ball.rgba", images, &explosion_small),
            flame_blue: load_opt("vfx/flame_blue.rgba", images, &explosion_small),
            spark_blue_1: load_opt("vfx/spark_blue_1.rgba", images, &explosion_small),
            spark_blue_2: load_opt("vfx/spark_blue_2.rgba", images, &explosion_small),
            brobocop_targeting: load_opt("vfx/brobocop_targeting.rgba", images, &explosion_small),
            revive_blast: load_opt("vfx/revive_blast.rgba", images, &explosion_small),
            demolition_freeze_puff: load_opt(
                "vfx/demolition_freeze_puff.rgba",
                images,
                &explosion_small,
            ),
            targetting_wave: load_opt("vfx/targetting_wave.rgba", images, &explosion_small),
            electric_shocks: [
                "vfx/electric_shock_1.rgba",
                "vfx/electric_shock_2.rgba",
                "vfx/electric_shock_3.rgba",
            ]
            .map(|path| load(path, images)),
            white_flash: load("vfx/white_flash.rgba", images),
            tear_gas: ["vfx/tear_gas_light.rgba", "vfx/tear_gas_dark.rgba"]
                .map(|path| load(path, images)),
            puff: load("vfx/puff.rgba", images),
            puff_large: load("vfx/puff_large.rgba", images),
            muzzle_flash: load("vfx/muzzle_flash.rgba", images),
            exclamation: load("vfx/exclamation.rgba", images),
            question: load("vfx/question.rgba", images),
        }
    }
}
