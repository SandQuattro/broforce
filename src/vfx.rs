//! Authentic Broforce combat VFX: multi-layered fireball & smoke explosions,
//! muzzle flashes, blood bursts & spinning gibs, terrain debris, Mook `!` alert
//! reaction bubbles, and trauma-based camera screen shake.

use std::f32::consts::FRAC_PI_2;
use std::path::Path;

use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::ecs::schedule::{IntoScheduleConfigs, ScheduleConfigs, ScheduleLabel};
use bevy::ecs::system::BoxedSystem;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::shader::ShaderRef;

use crate::assets::decor_prefabs::{Bit, Bits};
use crate::assets::{read_rgba_file, rgba_to_image};
use crate::cutscene::CutsceneState;
use crate::doodads::EnemyBullet;
use crate::flow::MissionFail;
use crate::gore::RED;
use crate::level::BiomeTheme;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::player::Bullet;
use crate::terrain::{TerrainGrid, collides_solid_centered};

pub const Z_VFX: f32 = -78.0;
const Z_VFX_STEP: f32 = 1e-4;
/// The shards in `Metal Shapnel.png`: left, right, and the drawn width.
const METAL_SHARDS: [(f32, f32, f32); 4] = [
    (0.0, 4.0, 5.0),
    (8.0, 12.0, 5.0),
    (16.0, 18.0, 3.0),
    (20.0, 26.0, 7.0),
];
/// Dust lies behind the blocks (prefab z 10 against 7..8), so the ground hides
/// its lower edge. The [`next_z`] sequence adds up to 4.
const Z_DUST: f32 = -165.0;
/// Behind the enemies.
const Z_BACK_FLAME: f32 = -104.0;
/// The dust shader (`Unlit/Depth Cutout With ColouredImage`) doubles `_TintColor`
/// (0.866, 0.866, 0.866, 0.3176). The factor above 1 whitens the grey pixels.
const DUST_TINT: f32 = 1.732;
const DUST_ALPHA: f32 = 0.635;
/// `Puff.Update`: `velocity *= 1 - dt * 15`.
const PUFF_DRAG: f32 = 15.0;
/// Pull of the `waterParticlesDrip` emitter.
const SWEAT_GRAVITY: f32 = 400.0;
const MAX_DEBRIS: usize = 1200;
const DEBRIS_GRAVITY: f32 = 680.0;
const MAX_DT: f32 = 0.0334;
/// `EffectsController.GreenBloodColor`.
pub(crate) const SLIME: Color = Color::srgb(0.479, 0.691, 0.219);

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

pub use platformer_core::camera::CameraShake;

/// Fullscreen space-warp post-process uniform attached to `Camera2d`.
///
/// Matches Broforce's `AssMouthDistortionEffect` + `Quick Distortion Wobble`
/// (`SphereBlur1` displacement ring) spawned by `NoisyCricket.MakeEffects`.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default, Debug)]
#[extract_app(bevy::render::RenderApp)]
pub struct DistortionUniform {
    /// Up to 4 simultaneous shockwave rings: `(center_u, center_v, radius_v, strength)`.
    pub waves: [Vec4; 4],
    /// `(aspect_ratio, 0, 0, 0)`.
    pub params: Vec4,
}

impl FullscreenMaterial for DistortionUniform {
    fn fragment_shader() -> ShaderRef {
        "shaders/distortion.wgsl".into()
    }

    fn schedule() -> impl ScheduleLabel + Clone {
        Core2d
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system
            .in_set(Core2dSystems::PostProcess)
            .before(tonemapping)
    }
}

/// Live world-space shockwave ring mirroring `DistortionGrow` (`Quick Distortion Wobble`).
///
/// Exact original `DistortionGrow.Update` runs at half-speed time (`t = dt * 0.5`),
/// growing `size += grow_rate * t`, decaying `grow_rate *= 1 - t * lerp_decrease`,
/// and rendering with `Clamp(_curAlpha * 2, 0, 1) * alpha_m` so the warp stays
/// strong and unmistakable across the whole expansion before smoothly fading out.
#[derive(Clone, Copy, Debug)]
pub struct ActiveDistortionWave {
    pub world_pos: Vec2,
    /// Current diameter in Broforce world pixels (`startSize`).
    pub size: f32,
    /// Expansion speed in px/s (`growRate`, applied with `t = 0.5 * dt`).
    pub grow_rate: f32,
    /// Velocity damping rate (`growRateLerpDecrease`).
    pub lerp_decrease: f32,
    /// Remaining half-speed lifetime (`_curAlpha`; `0.34` => `0.68s` visible!).
    pub alpha: f32,
    /// Peak shader displacement strength (`alphaM` scaled into screen UV).
    pub peak_strength: f32,
}

/// Resource tracking active space-warp shockwave rings projected into `DistortionUniform`.
#[derive(Resource, Default, Debug)]
pub struct DistortionWaves {
    pub waves: Vec<ActiveDistortionWave>,
}

impl DistortionWaves {
    /// Spawns Broforce's signature `Quick Distortion Wobble` (`wobblePuff` on `NoisyCricket`):
    /// bold, lingering (`~0.68s`) space-time lensing ring across the whole blast area!
    pub fn spawn_noisy_wobble(&mut self, world_pos: Vec2) {
        if self.waves.len() >= 4 {
            self.waves.remove(0);
        }
        self.waves.push(ActiveDistortionWave {
            world_pos,
            size: 52.0,
            grow_rate: 680.0,
            lerp_decrease: 2.0,
            alpha: 0.34,
            peak_strength: 0.068,
        });
    }

    /// Spawns `Quick Distortion Wobble Small` for heavy regular blasts (barrels, rockets).
    pub fn spawn_blast_wobble(&mut self, world_pos: Vec2) {
        if self.waves.len() >= 4 {
            self.waves.remove(0);
        }
        self.waves.push(ActiveDistortionWave {
            world_pos,
            size: 42.0,
            grow_rate: 520.0,
            lerp_decrease: 1.5,
            alpha: 0.18,
            peak_strength: 0.026,
        });
    }

    /// `distortionPinchGrowPrefab`, which shrinks.
    pub fn spawn_pinch(&mut self, world_pos: Vec2) {
        self.add(ActiveDistortionWave {
            world_pos,
            size: 144.0,
            grow_rate: -400.0,
            lerp_decrease: 3.0,
            alpha: 0.4,
            peak_strength: 0.6 * STRENGTH,
        });
    }

    /// `distortionWobbleGrowPrefab`.
    pub fn spawn_zone_end(&mut self, world_pos: Vec2) {
        self.add(ActiveDistortionWave {
            world_pos,
            size: 80.0,
            grow_rate: 1300.0,
            lerp_decrease: 2.0,
            alpha: 0.5,
            peak_strength: 2.0 * STRENGTH,
        });
    }

    /// `CreateDistortionWobbleLargeRingFullScreenEffect`. It is out of the picture long
    /// before its `alpha` of 9 is gone.
    pub fn spawn_large_ring(&mut self, world_pos: Vec2) {
        self.add(ActiveDistortionWave {
            world_pos,
            size: 80.0,
            grow_rate: 1355.0,
            lerp_decrease: 0.1,
            alpha: 0.9,
            peak_strength: 2.0 * STRENGTH,
        });
    }

    fn add(&mut self, wave: ActiveDistortionWave) {
        if self.waves.len() >= 4 {
            self.waves.remove(0);
        }
        self.waves.push(wave);
    }
}

/// The part of the screen that an `alphaM` of 1 moves a picture by.
const STRENGTH: f32 = 0.034;

/// Half of the level part in the picture of this camera.
pub fn picture_half(camera: &Camera, place: &Transform) -> Vec2 {
    let aspect = camera
        .logical_viewport_size()
        .filter(|s| s.y > 1.0)
        .map(|s| s.x / s.y)
        .unwrap_or(1728.0 / 990.0);
    let half_w = VIEW_HALF_WIDTH * place.scale.x;
    Vec2::new(half_w, half_w / aspect.max(0.1))
}

/// Steps all active `DistortionGrow` shockwaves using the original half-speed
/// clock (`t = clamp(dt * 0.5, 0, 0.033)`) and uploads UV rings to `Camera2d`.
pub fn update_distortion_waves(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    mut waves: ResMut<DistortionWaves>,
    mut cam_q: Query<(&Camera, &Transform, &mut DistortionUniform), With<ParallaxCamera>>,
) {
    if cutscene.is_some_and(|c| c.active) {
        // The pass is fullscreen and would warp the picture of the cutscene.
        for (_, _, mut uniform) in &mut cam_q {
            uniform.waves = [Vec4::ZERO; 4];
        }
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let t = (dt * 0.5).clamp(0.0, 0.033);
    for w in &mut waves.waves {
        w.size += w.grow_rate * t;
        w.grow_rate *= (1.0 - w.lerp_decrease * t).max(0.0);
        w.alpha = (w.alpha - t).max(0.0);
    }
    waves.waves.retain(|w| w.alpha > 0.002);

    let Ok((camera, cam_tf, mut uniform)) = cam_q.single_mut() else {
        return;
    };
    let Vec2 {
        x: half_w,
        y: half_h,
    } = picture_half(camera, cam_tf);
    let aspect = half_w / half_h;
    let cam_pos = cam_tf.translation.truncate();

    uniform.waves = [Vec4::ZERO; 4];
    uniform.params = Vec4::new(aspect, 0.0, 0.0, 0.0);
    for (slot, w) in uniform.waves.iter_mut().zip(waves.waves.iter()) {
        let u = 0.5 + (w.world_pos.x - cam_pos.x) / (2.0 * half_w);
        let v = 0.5 - (w.world_pos.y - cam_pos.y) / (2.0 * half_h);
        let radius_v = (w.size * 0.5) / (2.0 * half_h);
        // `DistortionGrow.Update`: `Clamp(_curAlpha * 2, 0, 1) * alphaM` keeps the
        // distortion punchy across the first half of expansion, then smoothly fades.
        let rendered_alpha = (w.alpha * 3.2).clamp(0.0, 1.0);
        let strength = rendered_alpha * w.peak_strength;
        *slot = Vec4::new(u, v, radius_v, strength);
    }
}

/// `ThemeHolder.leafColor` relative to Jungle's baked `Bits::Leaf` color
/// `(0.2471, 0.5843, 0.5059)` so biome-tinted leaves match `Map.GetLeafColor()`.
pub fn leaf_tint_for_theme(theme: BiomeTheme) -> Color {
    let target = match theme {
        BiomeTheme::BurningJungle => Color::srgb(0.3922, 0.1765, 0.0863),
        BiomeTheme::Desert => Color::srgb(0.5843, 0.5471, 0.2471),
        BiomeTheme::Hell => Color::srgb(0.1912, 0.1398, 0.1167),
        _ => return Color::WHITE,
    };
    let base = LinearRgba::from(Color::srgb(0.2471, 0.5843, 0.5059));
    let dst = LinearRgba::from(target);
    Color::LinearRgba(LinearRgba::new(
        dst.red / base.red,
        dst.green / base.green,
        dst.blue / base.blue,
        1.0,
    ))
}

/// Leaf burst emitted by `TreeFoliage.Shake` (`EffectsController.CreateLeafBurst`).
#[derive(Clone, Copy, Debug)]
struct LeafBurst {
    pos: Vec2,
    count: usize,
    vel: Vec2,
    force: f32,
    tint: Color,
}

/// Swaying jungle/biome tree (`TreeFoliage.Shake` / `TreeFoliage.Update` +
/// `DamageableScenery`): pivots around its grounded trunk root when blasts or
/// bullets hit the canopy, shedding fluttering leaves up to `max_leaves` (30).
/// Note: in shipped `/Applications/Broforce.app`, all `CoconutSpawner.cocunutDummies`
/// arrays are empty/null so trees never spawn coconuts.
#[derive(Component, Clone, Copy, Debug)]
pub struct SwayingFoliage {
    pub base_pos: Vec2,
    pub pivot: Vec2,
    pub canopy: Vec2,
    pub z: f32,
    pub angle: f32,
    pub angle_vel: f32,
    pub delay: f32,
    pub pending_impulse: f32,
    pub bend_back_delay: f32,
    /// `TreeFoliage.totalLeaves` / `maxTotalLeaves` (`30` on leafy trees, `0` on Hell).
    pub total_leaves: i32,
    pub max_leaves: i32,
    pub leaf_tint: Color,
    /// `DamageableScenery.lastHitTime`.
    pub last_hit_time: f32,
    /// Pending `(x_diff_norm, y_diff_norm, force)` for delayed shockwave leaf burst.
    pending_leaf_burst: Option<(Vec2, f32)>,
}

impl SwayingFoliage {
    /// `DamageableScenery.xRadius` / `yRadius`.
    const CANOPY_RADIUS: f32 = 32.0;
    /// `DamageableScenery.speedAbsorbM` on `Leaves_Front`.
    const SPEED_ABSORB: f32 = 0.5;
    /// `DamageableScenery.hitDelay` / `randomExtraDelay` / `chanceToActuallyShake`.
    const HIT_DELAY: f32 = 0.33;
    const RANDOM_EXTRA_DELAY: f32 = 0.30;
    const SHAKE_CHANCE: f32 = 0.333;
    /// `TreeFoliage.leafSpawningRange`.
    const LEAF_RANGE: f32 = 20.0;

    pub fn new(sprite_pos: Vec2, pivot: Vec2, z: f32) -> Self {
        Self {
            base_pos: sprite_pos,
            pivot,
            canopy: sprite_pos,
            z,
            angle: 0.0,
            angle_vel: 0.0,
            delay: 0.0,
            pending_impulse: 0.0,
            bend_back_delay: 0.0,
            total_leaves: 0,
            max_leaves: 0,
            leaf_tint: Color::WHITE,
            last_hit_time: -1.0,
            pending_leaf_burst: None,
        }
    }

    /// `TreeFoliage` + `DamageableScenery` on biome `trees` prefabs.
    pub fn with_canopy(
        sprite_pos: Vec2,
        pivot: Vec2,
        z: f32,
        canopy: Vec2,
        max_leaves: i32,
        theme: BiomeTheme,
    ) -> Self {
        Self {
            canopy,
            total_leaves: max_leaves,
            max_leaves,
            leaf_tint: leaf_tint_for_theme(theme),
            ..Self::new(sprite_pos, pivot, z)
        }
    }

    /// `TreeFoliage.Shake` leaf shedding calculation (`TreeFoliage.cs:143-157`).
    fn shed_leaves(&mut self, diff_norm: Vec2, force: f32, rng: &mut u32) -> Option<LeafBurst> {
        if self.max_leaves <= 0 || self.total_leaves <= 0 {
            return None;
        }
        let rand_count = 5.0 + (next_unit(rng) * 6.0).floor();
        let base = 1 + (rand_count * (1.2 - diff_norm.x.abs())) as i32;
        let num = base * self.total_leaves / self.max_leaves;
        if num > 2 {
            self.total_leaves = (self.total_leaves - num).max(0);
        }
        if num <= 0 {
            return None;
        }
        let vx = (1.0 - diff_norm.x.abs()) * diff_norm.x.signum() * force * 0.6;
        let vy = force * 0.25 + (1.0 - diff_norm.y.abs()) * diff_norm.y.signum() * force * 0.4;
        Some(LeafBurst {
            pos: self.canopy,
            count: num as usize,
            vel: Vec2::new(vx, vy),
            force: force * 0.3,
            tint: self.leaf_tint,
        })
    }

    fn apply_blast(&mut self, blast_pos: Vec2, radius: f32, rng: &mut u32) -> Option<LeafBurst> {
        let max_range = (radius * 3.2).max(128.0);
        let delta = self.pivot - blast_pos;
        let dist = delta.length();
        if dist > max_range {
            return None;
        }
        let falloff = (1.0 - dist / max_range).clamp(0.0, 1.0);
        // Push crown away from the blast: positive angle = counter-clockwise (left),
        // negative angle = clockwise (right).
        let dir = if delta.x >= 0.0 { -1.0 } else { 1.0 };
        let impulse = dir * falloff * 2.4;
        let diff_norm = (delta / max_range).clamp(Vec2::splat(-1.0), Vec2::splat(1.0));
        let leaf_force = 100.0 * falloff.max(0.25);
        // `TreeFoliage.shockWaveInstantDistance = 48f`, `shockWaveTravelSpeed = 200f`.
        let instant_dist = 48.0;
        if dist <= instant_dist {
            self.angle_vel = (self.angle_vel + impulse).clamp(-3.2, 3.2);
            self.bend_back_delay = 0.15;
            self.shed_leaves(diff_norm, leaf_force, rng)
        } else {
            let travel_delay = (dist - instant_dist) / 200.0;
            if self.delay <= 0.0 || travel_delay < self.delay {
                self.delay = travel_delay;
                self.pending_impulse = impulse;
                self.pending_leaf_burst = Some((diff_norm, leaf_force));
            }
            None
        }
    }

    /// `DamageableScenery.Knock(xI, yI)` called from `Map.PassThroughScenery`
    /// (`Projectile.cs:511`).
    fn knock_by_projectile(&mut self, vel: Vec2, now: f32, rng: &mut u32) -> Option<LeafBurst> {
        if now - self.last_hit_time <= Self::HIT_DELAY {
            return None;
        }
        self.last_hit_time = now + next_unit(rng) * Self::RANDOM_EXTRA_DELAY;
        if next_unit(rng) >= Self::SHAKE_CHANCE {
            return None;
        }
        let speed = vel.x.abs() + vel.y.abs();
        if speed <= 1.0 {
            return None;
        }
        let diff_norm = vel / speed;
        let force = speed * Self::SPEED_ABSORB;
        let dir = if diff_norm.x >= 0.0 { -1.0 } else { 1.0 };
        let impulse = dir * (1.1 - diff_norm.x.abs()) * (force * 0.008).min(1.6);
        self.angle_vel = (self.angle_vel + impulse).clamp(-3.2, 3.2);
        self.bend_back_delay = 0.15;
        self.shed_leaves(diff_norm, force, rng)
    }
}

fn spawn_leaf_burst(
    commands: &mut Commands,
    sprites: &VfxSprites,
    burst: LeafBurst,
    active_debris: &mut usize,
    rng: &mut u32,
    seq: &mut u32,
) {
    let cells = Bits::Leaf.cells();
    if cells.is_empty() {
        return;
    }
    for i in 0..burst.count {
        if *active_debris >= MAX_DEBRIS {
            break;
        }
        *active_debris += 1;
        let bit = &cells[i % cells.len()];
        let ox = (next_unit(rng) * 2.0 - 1.0) * SwayingFoliage::LEAF_RANGE;
        let oy = (next_unit(rng) * 2.0 - 1.0) * SwayingFoliage::LEAF_RANGE;
        let vx = burst.vel.x + (next_unit(rng) * 2.0 - 1.0) * burst.force;
        let vy = burst.vel.y + (next_unit(rng) * 2.0 - 1.0) * burst.force;
        let at = (burst.pos + Vec2::new(ox, oy)).extend(next_z(seq, 1.3));
        throw_bit_tinted(
            commands,
            &sprites.bits,
            (Bits::Leaf, bit),
            at,
            Vec2::new(vx, vy),
            burst.tint,
            rng,
        );
    }
}

/// Runs `Map.ShakeTrees`, `Map.PassThroughScenery` (`DamageableScenery.Knock`),
/// and `TreeFoliage.Update` spring-damper + leaf-burst physics on all biome trees.
#[allow(clippy::too_many_arguments)]
pub fn update_swaying_foliage(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    sprites: Option<Res<VfxSprites>>,
    mut reader: MessageReader<VfxEvent>,
    bullets: Query<(&Transform, &Bullet), Without<SwayingFoliage>>,
    enemy_bullets: Query<(&Transform, &EnemyBullet), Without<SwayingFoliage>>,
    debris_q: Query<(), With<DebrisParticle>>,
    mut q: Query<(&mut SwayingFoliage, &mut Transform)>,
    mut rng: Local<u32>,
    mut seq: Local<u32>,
) {
    let mut blasts = Vec::new();
    for ev in reader.read() {
        match *ev {
            VfxEvent::Explosion { pos, radius } => blasts.push((pos, radius)),
            VfxEvent::NoisyExplosion { pos, radius } => blasts.push((pos, radius.max(48.0))),
            _ => {}
        }
    }
    if cutscene.is_some_and(|c| c.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let now = time.elapsed_secs();
    let projectiles: Vec<(Vec2, Vec2)> = bullets
        .iter()
        .map(|(tf, b)| (tf.translation.truncate(), b.vel))
        .chain(
            enemy_bullets
                .iter()
                .map(|(tf, b)| (tf.translation.truncate(), b.vel)),
        )
        .filter(|(_, vel)| vel.length_squared() > 1.0)
        .collect();
    let mut active_debris = debris_q.iter().count();
    let mut bursts = Vec::new();

    for (mut sway, mut tf) in &mut q {
        for &(bpos, bradius) in &blasts {
            if let Some(burst) = sway.apply_blast(bpos, bradius, &mut rng) {
                bursts.push(burst);
            }
        }
        if sway.max_leaves > 0 && !projectiles.is_empty() {
            for &(ppos, pvel) in &projectiles {
                if (sway.canopy.x - ppos.x).abs() <= SwayingFoliage::CANOPY_RADIUS
                    && (sway.canopy.y - ppos.y).abs() <= SwayingFoliage::CANOPY_RADIUS
                    && let Some(burst) = sway.knock_by_projectile(pvel, now, &mut rng)
                {
                    bursts.push(burst);
                    break;
                }
            }
        }
        if sway.delay > 0.0 {
            sway.delay -= dt;
            if sway.delay <= 0.0 {
                sway.angle_vel = (sway.angle_vel + sway.pending_impulse).clamp(-3.2, 3.2);
                sway.pending_impulse = 0.0;
                sway.bend_back_delay = 0.15;
                if let Some((diff_norm, force)) = sway.pending_leaf_burst.take()
                    && let Some(burst) = sway.shed_leaves(diff_norm, force, &mut rng)
                {
                    bursts.push(burst);
                }
            }
        }
        if sway.angle.abs() < 0.001 && sway.angle_vel.abs() < 0.001 {
            if sway.angle != 0.0 {
                sway.angle = 0.0;
                sway.angle_vel = 0.0;
                tf.translation = sway.base_pos.extend(sway.z);
                tf.rotation = Quat::IDENTITY;
            }
            continue;
        }
        sway.angle = (sway.angle + sway.angle_vel * dt).clamp(-0.42, 0.42);
        if sway.bend_back_delay > 0.0 {
            sway.bend_back_delay = (sway.bend_back_delay - dt).max(0.0);
        } else {
            // `TreeFoliage.Update`: spring restoring torque `180 * angle` (scaled to radians: 42).
            sway.angle_vel -= sway.angle * 42.0 * dt;
        }
        sway.angle_vel *= (1.0 - 5.5 * dt).max(0.0);
        let rel = sway.base_pos - sway.pivot;
        let rot = Quat::from_rotation_z(sway.angle);
        let rotated = (rot * rel.extend(0.0)).truncate() + sway.pivot;
        tf.translation = rotated.extend(sway.z);
        tf.rotation = rot;
    }

    if let Some(sprites) = sprites.as_deref() {
        for burst in bursts {
            spawn_leaf_burst(
                &mut commands,
                sprites,
                burst,
                &mut active_debris,
                &mut rng,
                &mut seq,
            );
        }
    }
}

/// Terrain block material for `Block.EffectsDestroyed` / `BridgeBlock.EffectsDestroyed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockDebrisKind {
    Dirt,
    Stone,
    Wood,
}

/// Dust sheets of `EffectsController`: running, jumping, landing, and dash puffs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DustKind {
    Foot,
    Jump,
    Land,
    Dash,
}

/// Fall speed that raises landing dust (`TestVanDammeAnim.Land`).
pub const LAND_DUST_MIN_FALL: f32 = 70.0;
/// The one that shakes the grass ([`VfxEvent::HardLanding`]).
pub const HARD_LANDING: f32 = 100.0;

pub fn foot_dust(pos: Vec2, vel: Vec2, bloody: bool) -> VfxEvent {
    VfxEvent::Dust {
        kind: DustKind::Foot,
        pos,
        vel,
        flip: false,
        bloody,
    }
}

/// Dust kicked backwards by a stride (`AnimateActualNewRunningFrames`).
pub fn run_dust(feet: Vec2, facing: f32, bloody: bool) -> VfxEvent {
    foot_dust(
        feet + Vec2::new(0.0, 2.0),
        Vec2::new(-60.5 * facing, 1.0),
        bloody,
    )
}

/// Dust of a jump or a landing: it blows against the motion of a unit that moves
/// faster than 30 px/s.
pub fn puff_dust(kind: DustKind, feet: Vec2, vel_x: f32, facing: f32, bloody: bool) -> VfxEvent {
    VfxEvent::Dust {
        kind,
        pos: feet,
        vel: Vec2::ZERO,
        flip: vel_x.abs() >= 30.0 && facing > 0.0,
        bloody,
    }
}

/// Dust of a starting dash (`CreateDashPoofEffect_Local`): it turns with a bro
/// who already moves.
pub fn dash_dust(feet: Vec2, vel_x: f32, facing: f32) -> VfxEvent {
    VfxEvent::Dust {
        kind: DustKind::Dash,
        pos: feet,
        vel: Vec2::ZERO,
        flip: vel_x.abs() >= 1.0 && facing < 0.0,
        bloody: false,
    }
}

/// A doodad with a `gibHolderPrefab`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Breakable {
    SawBlade,
    /// Of a `MookDoorSliding`.
    DoorLeaf,
    Beehive,
    Cross,
    Egg,
    /// The rest of an egg after so many quarter turns to the left.
    OpenEgg(i32),
    /// Of a pipe of the aliens.
    Mouth,
    /// Of a `ProctolSpike`.
    Bone(crate::bone_trap::Stain),
    Helicopter,
}

/// Combat visual effect requests dispatched from gameplay systems.
#[derive(Message, Clone, Copy, Debug)]
pub enum VfxEvent {
    /// `TestVanDammeAnim.CreateGibEffects`: an enemy flies apart. `vel` is his
    /// speed and the force of the blow.
    Gibs {
        kind: crate::doodads::MookKind,
        headless: bool,
        feet: Vec2,
        vel: Vec2,
        crushed: bool,
    },
    /// The head of an enemy flies off (`decapitationGib`).
    Head {
        kind: crate::doodads::MookKind,
        feet: Vec2,
        vel: Vec2,
    },
    /// `EffectsController.CreateBloodParticles`.
    Blood {
        kind: crate::doodads::MookKind,
        pos: Vec2,
        count: u8,
        force: f32,
        vel: Vec2,
    },
    /// `EffectsController.CreateBloodParticles(BloodColor.Sewerage, ...)`
    /// (`PoopParticlesBig`/`Small`/`Dots` from City sewers).
    Sewage {
        pos: Vec2,
        count: u8,
        force: f32,
        vel: Vec2,
    },
    /// `EffectsController.CreateBloodGushEffect`: `vel` is the speed of the bullet.
    BloodGush {
        kind: crate::doodads::MookKind,
        pos: Vec2,
        vel: Vec2,
        /// Of a unit: with drops, and with stains on the back wall.
        is_wound: bool,
    },
    /// `Block.Bloody`: blood on one side of a block. `fully`: the whole side.
    StainBlock {
        cell: (i32, i32),
        side: crate::stains::Side,
        kind: crate::doodads::MookKind,
        fully: bool,
        /// `DecalInfo.position`: where a drop has hit the block.
        drop: Option<f32>,
    },
    /// `TestVanDammeAnim.Land` of somebody faster than 100 px/s. [`crate::grass`] tells
    /// whether one hears the ground or the leaves.
    HardLanding {
        feet: Vec2,
        who: crate::footsteps::Walker,
    },
    /// `EffectsController.SprayBlood`: blood on every block around.
    BloodBlast {
        kind: crate::doodads::MookKind,
        feet: Vec2,
    },
    /// `EffectsController.CreateBloodParticlesDrip`.
    BloodDrip {
        kind: crate::doodads::MookKind,
        pos: Vec2,
    },
    /// `EffectsController.CreateWaterDrip`.
    WaterDrip {
        pos: Vec2,
    },
    /// Drop of a tired bro (`BroBase.CreateSweatParticle`, `waterParticlesDrip`):
    /// `vel` is the velocity of the bro.
    Sweat {
        pos: Vec2,
        vel: Vec2,
    },
    Explosion {
        pos: Vec2,
        radius: f32,
    },
    /// `FullScreenFlashEffect.FlashHot`: the whole picture glows for a moment.
    HotFlash {
        pos: Vec2,
        strength: f32,
    },
    /// `FullScreenFlashEffect.FlashLightning`.
    Lightning {
        strength: f32,
    },
    /// Per-tile destruction shower (`Block.EffectsDestroyed` / `BridgeBlock.EffectsDestroyed`):
    /// 25 dirt/stone particles (dots + 4x4 clods) or 24 wood splinters per destroyed tile!
    BlockDestroyed {
        pos: Vec2,
        kind: BlockDebrisKind,
        blast_origin: Vec2,
    },
    NoisyExplosion {
        pos: Vec2,
        radius: f32,
    },
    NoisyBeamSegment {
        pos: Vec2,
        frame_time: f32,
    },
    NoisyMuzzleKick {
        pos: Vec2,
        facing: f32,
    },
    ShellCasing {
        pos: Vec2,
        facing: f32,
    },
    /// `Rambro.FireWeapon` exact `MachineGunShell` `Shrapnel` ejection:
    /// high over-the-shoulder arc `(-80*dir ± 30, +170 ± 30)`, `500 px/s²`
    /// gravity, `2.0..3.0 s` lifetime, and 90° right-angle pixel tumbling.
    RambroShellCasing {
        pos: Vec2,
        facing: f32,
    },
    /// `Grenade.CreateWarningEffect` (`puff_WarningRed Bigger`, 32×32×6 @ 0.025 s).
    RedWarningPulse {
        pos: Vec2,
    },
    /// `EffectsController.CreateRedWarningDiamondHuge`, which moves with the grenade.
    RedWarningDiamond {
        pos: Vec2,
        vel: Vec2,
    },
    /// `EffectsController.CreateUndeadSelfReviveEffect` at the feet.
    UndeadRise {
        pos: Vec2,
    },
    /// `EffectsController.CreateSummonMagicParticle`.
    Magic {
        pos: Vec2,
        vel: Vec2,
    },
    /// `EffectsController.CreateSlimeTrailParticle`.
    SlimeTrail {
        pos: Vec2,
    },
    /// `EffectsController.CreateBackgroundFlameParticle`: behind the enemies.
    BackFlame {
        pos: Vec2,
    },
    /// The same before the neck of a bone worm.
    ThroatFlame {
        pos: Vec2,
    },
    /// The head of a bone worm flies apart around its joint.
    WormHead {
        pos: Vec2,
        angle: f32,
    },
    /// The flash of `EffectsController.CreateSlimeExplosionSmall`.
    SlimePop {
        pos: Vec2,
    },
    /// The flash of `EffectsController.CreateSlimeExplosion`.
    SlimeBlast {
        pos: Vec2,
    },
    /// `EffectsController.CreatePuffDisappearRingEffect`.
    PuffRing {
        pos: Vec2,
    },
    /// `EffectsController.CreatePuffDisappearEffect`.
    PuffDisappear {
        pos: Vec2,
    },
    /// Parts of a broken doodad: `force` throws them away from the middle.
    DoodadGibs {
        doodad: Breakable,
        pos: Vec2,
        force: Vec2,
        vel: Vec2,
    },
    /// `EffectsController.CreateSlimeParticles`, `CreateSparkParticles` and
    /// `CreateDustParticles`: tiny squares of one colour.
    Dots {
        color: Color,
        pos: Vec2,
        spread: Vec2,
        force: f32,
        vel: Vec2,
        count: u8,
    },
    /// `FlashBangExplosion.lightExplosion` (`WhiteBallsExplosion`, 40×64×21 @ 0.02223 s).
    FlashBangPuff {
        pos: Vec2,
    },
    PlasmaTrail {
        pos: Vec2,
    },
    RocketSmoke {
        pos: Vec2,
    },
    BloodBurst {
        pos: Vec2,
        count: u8,
        big: bool,
    },
    GibSplat {
        pos: Vec2,
        vel: Vec2,
    },
    BloodDrop {
        pos: Vec2,
        vel: Vec2,
    },
    WoodDebris {
        pos: Vec2,
    },
    CageDebris {
        pos: Vec2,
    },
    /// `EffectsController.CreateScrapParticles`.
    Scrap {
        pos: Vec2,
    },
    /// What flies away from a broken decoration.
    Bits {
        bits: Bits,
        pos: Vec2,
        spread: f32,
        force: f32,
        vel: Vec2,
    },
    /// One piece of a kind.
    Bit {
        bits: Bits,
        kind: usize,
        pos: Vec2,
        vel: Vec2,
    },
    TileChip {
        pos: Vec2,
        wood: bool,
        count: u8,
    },
    MuzzleFlash {
        pos: Vec2,
        facing: f32,
    },
    AlertBubble {
        pos: Vec2,
    },
    /// `ReactionBubble` with the question mark, `over` the middle of a unit.
    QuestionBubble {
        whom: Entity,
        over: f32,
    },
    FlamePuff {
        pos: Vec2,
    },
    /// `Mook.flames`: a flame on a burning enemy.
    BodyFlame {
        pos: Vec2,
    },
    BarrelSparks {
        pos: Vec2,
    },
    CeilingDebris {
        pos: Vec2,
        stone: bool,
    },
    /// Dark demonic smoke wisps released by `Satan.ShootOffEvilSpunk` /
    /// `EvilParticle` during fade-in and death disintegration.
    EvilSpunk {
        pos: Vec2,
        count: u8,
    },
    /// Standalone fullscreen space-warp shockwave ring (`DistortionWobbleRing`,
    /// used by Anderbro's `MakeDashBlast`).
    DistortionRing {
        pos: Vec2,
    },
    /// Rising dust plume emitted by `ExplosionGroundWave` (`CreateGroundExplodePoofEffect`).
    GroundWavePoof {
        pos: Vec2,
        height_loss: f32,
        giant: bool,
    },
    /// Dust raised by feet (`EffectsController.CreateFootPoofEffect`,
    /// `CreateJumpPoofEffect`, and `CreateLandPoofEffect`).
    Dust {
        kind: DustKind,
        pos: Vec2,
        vel: Vec2,
        flip: bool,
        bloody: bool,
    },
    /// Start of an air dash (`EffectsController.CreateAirDashPoofEffect`):
    /// `vel` drifts and turns it.
    AirDashPoof {
        pos: Vec2,
        vel: Vec2,
    },
    /// Yellow ring of a hit (`EffectsController.CreateProjectilePopEffect` and
    /// `CreateProjectileLargePopEffect`): 16x16x4 or 32x32x5 @ `0.0334 s`.
    ProjectilePop {
        pos: Vec2,
        large: bool,
    },
    /// Crisp white impact flash (`EffectsController.CreateProjectilePopWhiteEffect`).
    WhitePop {
        pos: Vec2,
    },
    /// Cyan electric spark burst emitted at `ElectricZap` impact points.
    ElectricSparks {
        pos: Vec2,
    },
    /// `FlameWallExplosion` cell puff (`FlameWallTestFlame{7,4rendered,5}`,
    /// 32×32, 20 frames @ `0.0234 s`, `SpriteSM.offset.y = +6`).
    FlameWallPuff {
        pos: Vec2,
        dir: i32,
        delay: f32,
        /// Of the brute of Hell.
        hellish: bool,
    },
    /// `sparkParticleFloat` at the tip of the baton.
    TazerSpark {
        pos: Vec2,
    },
    /// `EffectsController.CreateElectricShock` before an enemy.
    ElectricShock {
        pos: Vec2,
    },
    /// `EffectsController.CreateWhiteFlashPop`.
    WhiteFlash {
        pos: Vec2,
    },
    /// `ExplosionTearGas` before the units or behind them.
    TearGas {
        pos: Vec2,
        in_front: bool,
    },
    /// `FreezeExplosion` cell puff (`DemolitionSpecialSpread`,
    /// 16×16, 8 frames @ `0.045 s`, `SpriteSM.offset.y = +8`).
    FreezeSpreadPuff {
        pos: Vec2,
    },
    /// `MatildaTargettingWave` cell wave (`TargettingWaveEffect`,
    /// 16×64, 32 frames @ `0.011 s`, `rotateExplosionSprite = 1`).
    TargettingWavePuff {
        pos: Vec2,
        dir_col: i32,
        dir_row: i32,
    },
    /// Standalone arcing smoke-plume burst (`EffectsController.CreatePlumes`,
    /// e.g. `RemoteControlExplosiveCar.MakeEffects`: 5 plumes @ `360 px/s`).
    Plumes {
        pos: Vec2,
        count: u8,
        speed: f32,
    },
    /// Directed laser beam segment (`DoubleBroSeven.StepLaser` `LineRenderer`).
    LaserBeam {
        start: Vec2,
        end: Vec2,
        width: f32,
        color: Color,
    },
    /// Pink smoke plumes emitted by Tank Bro's `callInTank` beacon (`GrenadeAirstrike.MakeEffects`).
    PinkPlumes {
        pos: Vec2,
    },
    /// Expanding blast flash ring (`EffectsController.CreateExplosionRangePop`, used by `TankbroBazookaBlast`).
    ExplosionRangePop {
        pos: Vec2,
        radius: f32,
    },
}

/// Helper so gameplay systems can emit VFX without failing in minimal headless
/// unit tests that do not register `Messages<VfxEvent>`.
pub fn emit_vfx(out: &mut Option<ResMut<Messages<VfxEvent>>>, ev: VfxEvent) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(ev);
    }
}

/// One-shot horizontal sprite-sheet animation (explosions, smoke, blood burst,
/// muzzle flash, `!` alert bubble).
#[derive(Component)]
pub struct AnimatedVfx {
    pub frame_w: f32,
    pub frame_h: f32,
    pub start_frame: usize,
    pub frames: usize,
    pub frame_time: f32,
    pub delay: f32,
    pub elapsed: f32,
    pub vel: Vec2,
}

/// Slows the puff down with [`PUFF_DRAG`].
#[derive(Component)]
pub struct PuffDrag;

/// Ballistic particle (blood droplets, spinning gibs, dirt/grass/wood shrapnel).
#[derive(Component)]
pub struct DebrisParticle {
    pub vel: Vec2,
    pub spin: f32,
    pub life: f32,
    pub max_life: f32,
    pub half: Vec2,
    pub bounce: f32,
}

/// Short-lived rotated solid-color beam sprite (e.g. Bond's Laser Wrist Watch).
#[derive(Component, Clone, Copy, Debug)]
pub struct BeamFade {
    pub life: f32,
    pub max_life: f32,
}

/// Optional 2D sprite-sheet grid layout (`cols` columns per row) for
/// `AnimatedVfx` sheets like `PlumePuffAnim` (`32x32` = 4x4 of `8x8`).
#[derive(Component, Clone, Copy, Debug)]
pub struct GridSheet {
    pub cols: usize,
}

/// Optional arcing smoke-plume emitter attached to fast explosion shrapnel
/// (`EffectsController.CreatePlumes` -> `PlumePuffAnim` fire-to-smoke trails).
#[derive(Component, Clone, Copy, Debug)]
pub struct PlumeTrail {
    pub timer: f32,
    pub interval: f32,
}

/// Optional authentic `Shrapnel` override for Rambro's `MachineGunShell`
/// casings: `500 px/s²` gravity and crisp 90° right-angle rotation snapping
/// (`rotateAtRightAngles = true`, `Shrapnel.cs:251`).
#[derive(Component)]
pub struct RightAngleShrapnel {
    pub angle: f32,
    pub gravity: f32,
}

/// `Shrapnel.seeSawFalling` and `deathOnBounce`.
#[derive(Component)]
pub struct Leaf {
    swing: f32,
    pace: f32,
}

impl Leaf {
    fn sway(&mut self, vel: &mut Vec2, dt: f32) {
        const SWAY: f32 = 300.0;
        *vel *= Vec2::ONE - Vec2::new(1.0, 2.0) * dt;
        self.swing += self.pace * dt;
        if vel.y < -8.0 {
            vel.x += self.swing.sin() * SWAY * dt;
        }
        if vel.y < 7.0 {
            vel.y -= (self.swing * 2.0).sin() * SWAY * dt;
        }
    }
}

pub(crate) fn next_unit(seed: &mut u32) -> f32 {
    if *seed == 0 {
        *seed = 0x4252_4F56;
    }
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*seed >> 8) as f32) / ((1u32 << 24) as f32)
}

fn next_z(seq: &mut u32, layer_bias: f32) -> f32 {
    let z = Z_VFX + layer_bias + ((*seq % 40_000) as f32) * Z_VFX_STEP;
    *seq = seq.wrapping_add(1);
    z
}

/// `Shrapnel.Launch`: one of the pictures in `strip`.
fn throw_bit(
    commands: &mut Commands,
    strip: &Handle<Image>,
    (bits, bit): (Bits, &Bit),
    at: Vec3,
    vel: Vec2,
    rng: &mut u32,
) {
    throw_bit_tinted(commands, strip, (bits, bit), at, vel, Color::WHITE, rng);
}

fn throw_bit_tinted(
    commands: &mut Commands,
    strip: &Handle<Image>,
    (bits, bit): (Bits, &Bit),
    at: Vec3,
    vel: Vec2,
    color: Color,
    rng: &mut u32,
) {
    let mut unit = || next_unit(rng);
    let life = (2.0 + unit()) * bit.life;
    let spin = (200.0 + unit() * 300.0) * bit.spin;
    let [left, top, w, h] = bit.rect;
    let sprite = Sprite {
        image: strip.clone(),
        rect: Some(Rect::new(left, top, left + w, top + h)),
        custom_size: Some(Vec2::new(w, h)),
        color,
        ..default()
    };
    let is_leaf = matches!(bits, Bits::Leaf | Bits::GrassLeaf | Bits::DryGrassLeaf);
    let debris = DebrisParticle {
        vel,
        spin: -vel.x.signum() * spin.to_radians(),
        life,
        max_life: life,
        half: Vec2::splat(bit.half),
        bounce: if is_leaf { 0.0 } else { 0.4 },
    };
    let falls = RightAngleShrapnel {
        angle: 0.0,
        gravity: bit.gravity,
    };
    let mut piece = commands.spawn((sprite, Transform::from_translation(at), debris, falls));
    if is_leaf {
        piece.insert(Leaf {
            swing: unit() * 100.0,
            pace: 8.0 + unit() * 5.0,
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_vfx(
    mut commands: Commands,
    sprites: Option<Res<VfxSprites>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut distortion: Option<ResMut<DistortionWaves>>,
    mut reader: MessageReader<VfxEvent>,
    debris_q: Query<(), With<DebrisParticle>>,
    mut rng: Local<u32>,
    mut seq: Local<u32>,
) {
    let Some(sprites) = sprites else {
        reader.clear();
        return;
    };
    let mut active_debris = debris_q.iter().count();
    for &ev in reader.read() {
        match ev {
            // `gore::spawn_gore`.
            VfxEvent::Gibs { .. }
            | VfxEvent::Head { .. }
            | VfxEvent::Blood { .. }
            | VfxEvent::Sewage { .. }
            | VfxEvent::BloodGush { .. }
            | VfxEvent::BloodDrip { .. }
            | VfxEvent::WaterDrip { .. }
            | VfxEvent::DoodadGibs { .. }
            | VfxEvent::WormHead { .. } => {}
            // `weather::update_weather`.
            VfxEvent::HotFlash { .. } | VfxEvent::Lightning { .. } => {}
            // `stains::stain_blocks`.
            VfxEvent::StainBlock { .. } | VfxEvent::BloodBlast { .. } => {}
            // `grass::hide_in_grass`.
            VfxEvent::HardLanding { .. } => {}
            VfxEvent::DistortionRing { pos } => {
                if let Some(dist) = distortion.as_deref_mut() {
                    dist.spawn_blast_wobble(pos);
                }
            }
            VfxEvent::GroundWavePoof {
                pos,
                height_loss,
                giant,
            } => {
                let base_h = if giant { 34.0 } else { 22.0 };
                let h = (base_h - height_loss).max(8.0);
                let w = if giant { 24.0 } else { 18.0 };
                commands.spawn((
                    Sprite {
                        image: sprites.smoke.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::new(w, h)),
                        color: Color::srgba(0.86, 0.78, 0.66, 0.85),
                        flip_x: next_unit(&mut rng) > 0.5,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + h * 0.45, next_z(&mut seq, 1.4)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 13,
                        frame_time: 0.026,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new((next_unit(&mut rng) * 2.0 - 1.0) * 10.0, 22.0),
                    },
                ));
                let chips = if giant { 4 } else { 2 };
                for _ in 0..chips {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = std::f32::consts::PI * (0.25 + next_unit(&mut rng) * 0.5);
                    let spd = (if giant { 90.0 } else { 55.0 }) + next_unit(&mut rng) * 70.0;
                    let life = 0.28 + next_unit(&mut rng) * 0.28;
                    commands.spawn((
                        Sprite {
                            image: sprites.dirt_bit_dot.clone(),
                            custom_size: Some(Vec2::splat(3.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y + 4.0, next_z(&mut seq, 1.5)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.5),
                            bounce: 0.3,
                        },
                    ));
                }
            }
            VfxEvent::Dust {
                kind,
                pos,
                vel,
                flip,
                bloody,
            } => {
                // Prefab `pixelDimensions`, `offset.y`, `frames`, and `frameRate`.
                let (image, side, offset_y, frames, frame_time) = match kind {
                    DustKind::Foot => {
                        let idx = ((next_unit(&mut rng) * 3.0) as usize).min(2);
                        (&sprites.foot_poofs[idx], 8.0, 0.0, 8, 0.0334)
                    }
                    DustKind::Jump => (&sprites.jump_poof, 16.0, 8.0, 8, 0.045),
                    DustKind::Land => (&sprites.land_poof, 32.0, 16.0, 12, 0.033),
                    DustKind::Dash => (&sprites.dash_poof, 32.0, 16.0, 12, 0.0334),
                };
                let rest = if bloody { 0.0 } else { DUST_TINT };
                commands.spawn((
                    Sprite {
                        image: image.clone(),
                        rect: Some(Rect::new(0.0, 0.0, side, side)),
                        custom_size: Some(Vec2::splat(side)),
                        color: Color::srgba(DUST_TINT, rest, rest, DUST_ALPHA),
                        flip_x: flip,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + offset_y, next_z(&mut seq, Z_DUST - Z_VFX)),
                    AnimatedVfx {
                        frame_w: side,
                        frame_h: side,
                        start_frame: 0,
                        frames,
                        frame_time,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel,
                    },
                    PuffDrag,
                ));
            }
            VfxEvent::AirDashPoof { pos, vel } => {
                let turn = if vel.y != 0.0 { FRAC_PI_2 } else { 0.0 };
                commands.spawn((
                    Sprite {
                        image: sprites.air_dash_poof.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        color: Color::srgba(DUST_TINT, DUST_TINT, DUST_TINT, DUST_ALPHA),
                        flip_x: vel.x < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.6))
                        .with_rotation(Quat::from_rotation_z(turn)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 9,
                        frame_time: 0.0334,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel,
                    },
                    PuffDrag,
                ));
            }
            VfxEvent::Sweat { pos, vel } => {
                if active_debris >= MAX_DEBRIS {
                    continue;
                }
                active_debris += 1;
                let mut unit = || next_unit(&mut rng) * 2.0 - 1.0;
                // `Random.insideUnitCircle` and the 2 px radius of `CreateWaterDrip`.
                let r = Vec2::new(unit(), unit()).clamp_length_max(1.0);
                let start = pos + r * Vec2::new(4.0, 2.0) + 2.0 * Vec2::new(unit(), unit());
                let life = 1.0 + next_unit(&mut rng);
                let size = 1.0 + 0.2 * next_unit(&mut rng);
                commands.spawn((
                    Sprite {
                        custom_size: Some(Vec2::splat(size)),
                        ..default()
                    },
                    Transform::from_xyz(start.x, start.y, next_z(&mut seq, 1.5)),
                    DebrisParticle {
                        vel: vel * 0.7 + Vec2::new(r.x * 60.0, 60.0 + r.y * 30.0),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(size * 0.5),
                        bounce: 0.35,
                    },
                    RightAngleShrapnel {
                        angle: 0.0,
                        gravity: SWEAT_GRAVITY,
                    },
                ));
            }
            VfxEvent::ProjectilePop { pos, large } => {
                let (image, side, frames) = if large {
                    (&sprites.puff_large, 32.0, 5)
                } else {
                    (&sprites.puff, 16.0, 4)
                };
                commands.spawn((
                    Sprite {
                        image: image.clone(),
                        rect: Some(Rect::new(0.0, 0.0, side, side)),
                        custom_size: Some(Vec2::splat(side)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.6)),
                    AnimatedVfx {
                        frame_w: side,
                        frame_h: side,
                        start_frame: 0,
                        frames,
                        frame_time: 0.0334,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::WhitePop { pos } => {
                commands.spawn((
                    Sprite {
                        image: sprites.muzzle_flash.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        color: Color::srgba(1.0, 1.0, 1.0, 0.95),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.6)),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 16.0,
                        start_frame: 0,
                        frames: 4,
                        frame_time: 0.02,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::FlameWallPuff {
                pos,
                dir,
                delay,
                hellish,
            } => {
                let idx = ((next_unit(&mut rng) * 3.0) as usize).min(2);
                let vis = if delay > 0.0 {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                };
                commands.spawn((
                    Sprite {
                        image: sprites.flame_wall_puffs[idx].clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        flip_x: dir < 0,
                        // `_TintColor` of 1, 0.35, 0.35 instead of 0.5.
                        color: if hellish {
                            Color::srgb(2.0, 0.69, 0.69)
                        } else {
                            Color::WHITE
                        },
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 6.0, next_z(&mut seq, 1.9)),
                    vis,
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 20,
                        frame_time: 0.0234,
                        delay,
                        elapsed: 0.0,
                        vel: Vec2::new(dir as f32 * 66.0, 0.0),
                    },
                ));
            }
            VfxEvent::TazerSpark { pos } => {
                let way = Vec2::new(next_unit(&mut rng), next_unit(&mut rng)) * 2.0 - 1.0;
                let at = pos + way * 1.5;
                let color = Color::srgb(next_unit(&mut rng), 1.0, 1.0);
                let size = 1.0 + 0.5 * next_unit(&mut rng);
                let energy = 0.5 + 0.5 * next_unit(&mut rng);
                commands.spawn((
                    Sprite::from_color(color, Vec2::splat(size)),
                    Transform::from_xyz(at.x, at.y, next_z(&mut seq, 2.3)),
                    AnimatedVfx {
                        frame_w: 1.0,
                        frame_h: 1.0,
                        start_frame: 0,
                        frames: 1,
                        frame_time: energy * (0.1 + 0.3 * next_unit(&mut rng)),
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::ElectricShock { pos } => {
                let which = (next_unit(&mut rng) * 3.0) as usize % 3;
                let shift = Vec2::new(next_unit(&mut rng), next_unit(&mut rng)) * 2.0 - 1.0;
                let at = pos + shift;
                commands.spawn((
                    Sprite {
                        image: sprites.electric_shocks[which].clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        flip_x: next_unit(&mut rng) < 0.5,
                        ..default()
                    },
                    Transform::from_xyz(at.x, at.y, next_z(&mut seq, 1.9)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 16,
                        frame_time: 0.0225,
                        delay: next_unit(&mut rng) * 0.02,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::WhiteFlash { pos } => {
                commands.spawn((
                    Sprite {
                        image: sprites.white_flash.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 48.0, 48.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.65)),
                    AnimatedVfx {
                        frame_w: 48.0,
                        frame_h: 48.0,
                        start_frame: 0,
                        frames: 10,
                        frame_time: 0.02223,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::TearGas { pos, in_front } => {
                let [light, dark] = &sprites.tear_gas;
                let is_light = in_front || next_unit(&mut rng) < 0.5;
                let (lift, z, color) = if in_front {
                    (14.0, 2.65, Color::srgb(0.657, 0.777, 0.941))
                } else {
                    (8.0, Z_BACK_FLAME - Z_VFX, Color::srgb(0.292, 0.452, 0.64))
                };
                commands.spawn((
                    Sprite {
                        image: if is_light { light } else { dark }.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        flip_x: next_unit(&mut rng) < 0.5,
                        color,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + lift, next_z(&mut seq, z)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 27,
                        frame_time: 0.02,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::FreezeSpreadPuff { pos } => {
                commands.spawn((
                    Sprite {
                        image: sprites.demolition_freeze_puff.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 8.0, next_z(&mut seq, 1.9)),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 16.0,
                        start_frame: 0,
                        frames: 8,
                        frame_time: 0.045,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::TargettingWavePuff {
                pos,
                dir_col,
                dir_row,
            } => {
                let angle = if dir_row < 0 {
                    std::f32::consts::PI
                } else if dir_col > 0 {
                    -std::f32::consts::FRAC_PI_2
                } else if dir_col < 0 {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.0
                };
                commands.spawn((
                    Sprite {
                        image: sprites.targetting_wave.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 64.0)),
                        custom_size: Some(Vec2::new(16.0, 64.0)),
                        // `ExplosionTargettingWave` material uses `_TintColor = (0.5, 0.5, 0.5, 0.08235)`
                        // with Unity's 2× Particles shader -> effective alpha `~0.165`.
                        color: Color::srgba(1.0, 1.0, 1.0, 0.165),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.9))
                        .with_rotation(Quat::from_rotation_z(angle)),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 64.0,
                        start_frame: 0,
                        frames: 32,
                        frame_time: 0.011,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::Plumes { pos, count, speed } => {
                let n = count.max(1) as usize;
                for i in 0..n {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let frac = (i as f32 + 0.5) / n as f32;
                    let ang = std::f32::consts::PI * (0.14 + frac * 0.72)
                        + (next_unit(&mut rng) * 2.0 - 1.0) * 0.14;
                    let spd = speed * (0.85 + next_unit(&mut rng) * 0.30);
                    let life = 0.45 + next_unit(&mut rng) * 0.30;
                    commands.spawn((
                        Sprite {
                            image: sprites.spark_fire_1.clone(),
                            custom_size: Some(Vec2::splat(3.5)),
                            color: Color::srgb(1.0, 0.85, 0.25),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.1)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(2.0),
                            bounce: 0.3,
                        },
                        PlumeTrail {
                            timer: 0.0,
                            interval: 0.024,
                        },
                    ));
                }
            }
            VfxEvent::ElectricSparks { pos } => {
                for i in 0..8 {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = next_unit(&mut rng) * std::f32::consts::TAU;
                    let spd = 85.0 + next_unit(&mut rng) * 110.0;
                    let img = if i % 2 == 0 {
                        sprites.spark_blue_1.clone()
                    } else {
                        sprites.spark_blue_2.clone()
                    };
                    let life = 0.22 + next_unit(&mut rng) * 0.25;
                    commands.spawn((
                        Sprite {
                            image: img,
                            custom_size: Some(Vec2::splat(3.5)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.6)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd + 35.0),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.5),
                            bounce: 0.45,
                        },
                    ));
                }
            }
            VfxEvent::Explosion { pos, radius } => {
                let scale = (radius / 36.0).clamp(0.65, 1.85);
                if let Some(s) = shake.as_deref_mut() {
                    s.add((radius / 48.0).clamp(0.35, 0.95));
                }
                if radius >= 44.0
                    && let Some(dist) = distortion.as_deref_mut()
                {
                    dist.spawn_blast_wobble(pos);
                }
                // Central large fireball (`ExplosionBallLarge`: frames 1..32, starting
                // on the bright white flash rather than the black silhouette f0).
                commands.spawn((
                    Sprite {
                        image: sprites.explosion_large.clone(),
                        rect: Some(Rect::new(64.0, 0.0, 128.0, 64.0)),
                        custom_size: Some(Vec2::splat(64.0 * scale)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.0)),
                    AnimatedVfx {
                        frame_w: 64.0,
                        frame_h: 64.0,
                        start_frame: 1,
                        frames: 31,
                        frame_time: 0.017,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                // Orbiting secondary fireballs (`ExplosionSmallBall`: frames 1..20).
                let puff_count = if radius >= 44.0 { 6 } else { 3 };
                for i in 0..puff_count {
                    let ang = (i as f32 / puff_count as f32) * std::f32::consts::TAU
                        + next_unit(&mut rng) * 0.9;
                    let dist = radius * (0.25 + next_unit(&mut rng) * 0.42);
                    let off = Vec2::new(ang.cos(), ang.sin()) * dist;
                    let delay = 0.02 + next_unit(&mut rng) * 0.09;
                    commands.spawn((
                        Sprite {
                            image: sprites.explosion_small.clone(),
                            rect: Some(Rect::new(32.0, 0.0, 64.0, 32.0)),
                            custom_size: Some(Vec2::splat(32.0 * scale.min(1.35))),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + off.x, pos.y + off.y, next_z(&mut seq, 2.2)),
                        Visibility::Hidden,
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame: 1,
                            frames: 19,
                            frame_time: 0.02,
                            delay,
                            elapsed: 0.0,
                            vel: Vec2::new(off.x * 0.6, 18.0),
                        },
                    ));
                }
                // Rising dark smoke puffs (`smoke1`: 13 frames of 32x32).
                let smoke_count = if radius >= 44.0 { 5 } else { 3 };
                for _ in 0..smoke_count {
                    let ox = (next_unit(&mut rng) * 2.0 - 1.0) * radius * 0.5;
                    let oy = (next_unit(&mut rng) * 2.0 - 1.0) * radius * 0.35;
                    let delay = 0.05 + next_unit(&mut rng) * 0.12;
                    commands.spawn((
                        Sprite {
                            image: sprites.smoke.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                            custom_size: Some(Vec2::splat(28.0 + next_unit(&mut rng) * 16.0)),
                            color: Color::srgba(1.0, 1.0, 1.0, 0.85),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 0.8)),
                        Visibility::Hidden,
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame: 0,
                            frames: 13,
                            frame_time: 0.038,
                            delay,
                            elapsed: 0.0,
                            vel: Vec2::new(ox * 0.5, 30.0 + next_unit(&mut rng) * 25.0),
                        },
                    ));
                }
                // `EffectsController.CreateSparkShower` (`BarrelBlock.Explode`: 45..70
                // hot yellow→orange→red sparks bursting from the blast core).
                let spark_count = if radius >= 44.0 { 55 } else { 28 };
                for i in 0..spark_count {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = next_unit(&mut rng) * std::f32::consts::TAU;
                    let spd = 70.0 + next_unit(&mut rng) * 210.0;
                    let red_t = (1.0 - next_unit(&mut rng)) * 0.6;
                    let col = Color::srgb(1.0, 1.0 - red_t * 0.82, 0.30 * (1.0 - red_t));
                    let img = if i % 2 == 0 {
                        sprites.spark_fire_1.clone()
                    } else {
                        sprites.spark_fire_2.clone()
                    };
                    let life = 0.28 + next_unit(&mut rng) * 0.55;
                    let ox = (next_unit(&mut rng) * 2.0 - 1.0) * 6.0;
                    let oy = (next_unit(&mut rng) * 2.0 - 1.0) * 6.0;
                    commands.spawn((
                        Sprite {
                            image: img,
                            custom_size: Some(Vec2::splat(2.5 + next_unit(&mut rng) * 1.2)),
                            color: col,
                            ..default()
                        },
                        Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 2.35)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd + 115.0),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.2),
                            bounce: 0.55,
                        },
                    ));
                }
                // `EffectsController.CreatePlumes` (`BarrelBlock.Explode`: 3 fast arcing
                // smoke-plume trails flung upward leaving `PlumePuffAnim` fire→smoke clouds).
                let plume_count = if radius >= 44.0 { 3 } else { 2 };
                for i in 0..plume_count {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let frac = (i as f32 + 0.5) / plume_count as f32;
                    let ang = std::f32::consts::PI * (0.18 + frac * 0.64)
                        + (next_unit(&mut rng) * 2.0 - 1.0) * 0.14;
                    let spd =
                        (if radius >= 44.0 { 260.0 } else { 200.0 }) + next_unit(&mut rng) * 70.0;
                    let life = 0.42 + next_unit(&mut rng) * 0.28;
                    commands.spawn((
                        Sprite {
                            image: sprites.spark_fire_1.clone(),
                            custom_size: Some(Vec2::splat(3.5)),
                            color: Color::srgb(1.0, 0.85, 0.25),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.1)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(2.0),
                            bounce: 0.3,
                        },
                        PlumeTrail {
                            timer: 0.0,
                            interval: 0.026,
                        },
                    ));
                }
                // Baseline flying dirt & grass chunks (even for mid-air blasts; carved
                // tiles also emit per-tile `BlockDestroyed` showers of 24-25 particles).
                let chunks = if radius >= 44.0 { 14 } else { 8 };
                for i in 0..chunks {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = std::f32::consts::PI * (0.08 + next_unit(&mut rng) * 0.84);
                    let spd = 95.0 + next_unit(&mut rng) * 200.0;
                    let (img, rect, sz) = if i % 4 == 0 {
                        (sprites.grass_shrapnel.clone(), None, Vec2::new(8.0, 4.0))
                    } else if i % 2 == 0 {
                        let col = ((next_unit(&mut rng) * 4.0) as usize).min(3) as f32;
                        let row = if next_unit(&mut rng) < 0.65 { 0.0 } else { 1.0 };
                        (
                            sprites.dirt_bit_1.clone(),
                            Some(Rect::new(
                                col * 4.0,
                                row * 4.0,
                                (col + 1.0) * 4.0,
                                (row + 1.0) * 4.0,
                            )),
                            Vec2::splat(4.5),
                        )
                    } else {
                        (sprites.dirt_shrapnel.clone(), None, Vec2::splat(4.5))
                    };
                    let life = 0.55 + next_unit(&mut rng) * 0.70;
                    commands.spawn((
                        Sprite {
                            image: img,
                            rect,
                            custom_size: Some(sz),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.4)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: (next_unit(&mut rng) * 2.0 - 1.0) * 18.0,
                            life,
                            max_life: life,
                            half: sz * 0.4,
                            bounce: 0.4,
                        },
                    ));
                }
            }
            VfxEvent::BlockDestroyed {
                pos,
                kind,
                blast_origin,
            } => {
                // Exact `Block.EffectsDestroyed` (`25` dirt/stone particles: dust dots +
                // 4x4 dirt/boulder chunks) and `BridgeBlock.EffectsDestroyed` (`24` wood
                // splinters) per carved tile!
                let away = (pos - blast_origin).normalize_or_zero();
                match kind {
                    BlockDebrisKind::Wood => {
                        for _ in 0..24 {
                            if active_debris >= MAX_DEBRIS {
                                break;
                            }
                            active_debris += 1;
                            let ox = (next_unit(&mut rng) * 2.0 - 1.0) * 9.0;
                            let oy = (next_unit(&mut rng) * 2.0 - 1.0) * 9.0;
                            let ang = std::f32::consts::PI * (0.08 + next_unit(&mut rng) * 0.84);
                            let spd = 85.0 + next_unit(&mut rng) * 170.0;
                            let life = 0.55 + next_unit(&mut rng) * 0.65;
                            let w = 6.0 + next_unit(&mut rng) * 3.0;
                            commands.spawn((
                                Sprite {
                                    image: sprites.wood_shrapnel.clone(),
                                    custom_size: Some(Vec2::new(w, 4.0)),
                                    ..default()
                                },
                                Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 1.35)),
                                DebrisParticle {
                                    vel: Vec2::new(
                                        ang.cos() * spd + away.x * 75.0,
                                        ang.sin() * spd + away.y * 45.0 + 35.0,
                                    ),
                                    spin: (next_unit(&mut rng) * 2.0 - 1.0) * 22.0,
                                    life,
                                    max_life: life,
                                    half: Vec2::new(3.0, 2.0),
                                    bounce: 0.42,
                                },
                            ));
                        }
                    }
                    BlockDebrisKind::Dirt | BlockDebrisKind::Stone => {
                        let stone = kind == BlockDebrisKind::Stone;
                        for i in 0..25 {
                            if active_debris >= MAX_DEBRIS {
                                break;
                            }
                            active_debris += 1;
                            let ox = (next_unit(&mut rng) * 2.0 - 1.0) * 6.0;
                            let oy = (next_unit(&mut rng) * 2.0 - 1.0) * 6.0;
                            let ang = next_unit(&mut rng) * std::f32::consts::TAU;
                            let is_dot = i < 10;
                            let spd = if is_dot {
                                105.0 + next_unit(&mut rng) * 185.0
                            } else {
                                75.0 + next_unit(&mut rng) * 155.0
                            };
                            let (img, rect, sz, tint) = if is_dot {
                                (
                                    sprites.dirt_bit_dot.clone(),
                                    None,
                                    Vec2::splat(2.5),
                                    if stone {
                                        Color::srgb(0.68, 0.70, 0.74)
                                    } else {
                                        Color::WHITE
                                    },
                                )
                            } else if i < 13 && stone {
                                let cell = ((next_unit(&mut rng) * 16.0) as usize).min(15);
                                let gx = (cell % 4) as f32 * 8.0;
                                let gy = (cell / 4) as f32 * 8.0;
                                (
                                    sprites.boulder_gibs.clone(),
                                    Some(Rect::new(gx, gy, gx + 8.0, gy + 8.0)),
                                    Vec2::splat(6.5),
                                    Color::WHITE,
                                )
                            } else if i < 13 {
                                (
                                    sprites.grass_shrapnel.clone(),
                                    None,
                                    Vec2::new(7.0, 3.5),
                                    Color::WHITE,
                                )
                            } else {
                                let col = ((next_unit(&mut rng) * 4.0) as usize).min(3) as f32;
                                let row = if next_unit(&mut rng) < 0.65 { 0.0 } else { 1.0 };
                                let sheet = if i % 2 == 0 {
                                    sprites.dirt_bit_1.clone()
                                } else {
                                    sprites.dirt_bit_2.clone()
                                };
                                (
                                    sheet,
                                    Some(Rect::new(
                                        col * 4.0,
                                        row * 4.0,
                                        (col + 1.0) * 4.0,
                                        (row + 1.0) * 4.0,
                                    )),
                                    Vec2::splat(4.5),
                                    if stone {
                                        Color::srgb(0.66, 0.68, 0.72)
                                    } else {
                                        Color::WHITE
                                    },
                                )
                            };
                            let life = if is_dot {
                                0.40 + next_unit(&mut rng) * 0.45
                            } else {
                                0.65 + next_unit(&mut rng) * 0.75
                            };
                            commands.spawn((
                                Sprite {
                                    image: img,
                                    rect,
                                    custom_size: Some(sz),
                                    color: tint,
                                    ..default()
                                },
                                Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 1.4)),
                                DebrisParticle {
                                    vel: Vec2::new(
                                        ang.cos() * spd + away.x * 85.0,
                                        ang.sin().abs() * spd * 0.85 + away.y * 50.0 + 40.0,
                                    ),
                                    spin: if is_dot {
                                        0.0
                                    } else {
                                        (next_unit(&mut rng) * 2.0 - 1.0) * 18.0
                                    },
                                    life,
                                    max_life: life,
                                    half: sz * 0.4,
                                    bounce: if is_dot { 0.25 } else { 0.40 },
                                },
                            ));
                        }
                    }
                }
            }
            VfxEvent::NoisyBeamSegment { pos, frame_time } => {
                // `NoisyCricket.RunBeam` (`Noisy Cricket Beam`: 16x8, 9 frames vibrating
                // cyan sine-wave beam) + `RunCricketEffects` blue electric sparks.
                commands.spawn((
                    Sprite {
                        image: sprites.noisy_beam.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 8.0)),
                        custom_size: Some(Vec2::new(16.0, 10.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.35)),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 8.0,
                        start_frame: 0,
                        frames: 9,
                        frame_time: frame_time.clamp(0.018, 0.055),
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                for i in 0..2 {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = next_unit(&mut rng) * std::f32::consts::TAU;
                    let spd = 35.0 + next_unit(&mut rng) * 75.0;
                    let img = if i % 2 == 0 {
                        sprites.spark_blue_1.clone()
                    } else {
                        sprites.spark_blue_2.clone()
                    };
                    let life = 0.16 + next_unit(&mut rng) * 0.22;
                    commands.spawn((
                        Sprite {
                            image: img,
                            custom_size: Some(Vec2::splat(3.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.4)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.2),
                            bounce: 0.4,
                        },
                    ));
                }
            }
            VfxEvent::NoisyMuzzleKick { pos, facing } => {
                // `Brononymous.FireWeapon`: rumbleAmountPerShot = 0.80 + crisp cyan
                // plasma discharge pop at the tiny silver pistol barrel.
                if let Some(s) = shake.as_deref_mut() {
                    s.add(0.42);
                }
                commands.spawn((
                    Sprite {
                        image: sprites.noisy_ball.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(22.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + facing * 2.0, pos.y, next_z(&mut seq, 2.55)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 7,
                        frame_time: 0.02,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                for i in 0..5 {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let spread = (next_unit(&mut rng) * 2.0 - 1.0) * 1.1;
                    let spd = 90.0 + next_unit(&mut rng) * 130.0;
                    let img = if i % 2 == 0 {
                        sprites.spark_blue_1.clone()
                    } else {
                        sprites.spark_blue_2.clone()
                    };
                    let life = 0.18 + next_unit(&mut rng) * 0.22;
                    commands.spawn((
                        Sprite {
                            image: img,
                            custom_size: Some(Vec2::splat(3.2)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.5)),
                        DebrisParticle {
                            vel: Vec2::new(facing * spread.cos() * spd, spread.sin() * spd + 30.0),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.2),
                            bounce: 0.45,
                        },
                    ));
                }
            }
            VfxEvent::NoisyExplosion { pos, radius } => {
                // `NoisyCricket.MakeEffects`: huge camera shake (`0.9`), expanding
                // `Noisy Cricket Ball` plasma ring + outer distortion shockwave +
                // 6x `flame_blue` electric blue plasma fireballs + smoke + blue sparks!
                if let Some(s) = shake.as_deref_mut() {
                    s.add(0.88);
                }
                if let Some(dist) = distortion.as_deref_mut() {
                    dist.spawn_noisy_wobble(pos);
                }
                let scale = (radius / 28.0).clamp(0.85, 1.6);
                // Core blinding white-to-cyan expanding shockwave orb (`Noisy Cricket Ball`).
                commands.spawn((
                    Sprite {
                        image: sprites.noisy_ball.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(44.0 * scale)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.3)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 7,
                        frame_time: 0.0333,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                // Outer sonic shockwave ring (`Quick Distortion Wobble` / `CreateExplosionRangePop`).
                commands.spawn((
                    Sprite {
                        image: sprites.noisy_ball.clone(),
                        rect: Some(Rect::new(64.0, 0.0, 96.0, 32.0)),
                        custom_size: Some(Vec2::splat(68.0 * scale)),
                        color: Color::srgba(0.65, 0.95, 1.0, 0.78),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.25)),
                    Visibility::Hidden,
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 2,
                        frames: 5,
                        frame_time: 0.034,
                        delay: 0.035,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                // 6x `flame_blue` electric blue plasma fireballs (`fire1`/`fire2`/`fire3` x2).
                for i in 0..6 {
                    let ang = (i as f32 / 6.0) * std::f32::consts::TAU + next_unit(&mut rng) * 0.65;
                    let dist = radius * (0.2 + next_unit(&mut rng) * 0.35);
                    let off = Vec2::new(ang.cos(), ang.sin()) * dist;
                    let delay = 0.03 + next_unit(&mut rng) * 0.14;
                    commands.spawn((
                        Sprite {
                            image: sprites.flame_blue.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                            custom_size: Some(Vec2::splat(
                                (28.0 + next_unit(&mut rng) * 10.0) * scale,
                            )),
                            flip_x: next_unit(&mut rng) > 0.5,
                            ..default()
                        },
                        Transform::from_xyz(pos.x + off.x, pos.y + off.y, next_z(&mut seq, 2.15)),
                        Visibility::Hidden,
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame: 0,
                            frames: 10,
                            frame_time: 0.0334,
                            delay,
                            elapsed: 0.0,
                            vel: Vec2::new(off.x * 1.4, 24.0 + off.y * 1.1),
                        },
                    ));
                }
                // Rising smoke puffs (`smoke1` / `smoke2`).
                for _ in 0..3 {
                    let ox = (next_unit(&mut rng) * 2.0 - 1.0) * radius * 0.35;
                    let oy = (next_unit(&mut rng) * 2.0 - 1.0) * radius * 0.25;
                    let delay = 0.05 + next_unit(&mut rng) * 0.1;
                    commands.spawn((
                        Sprite {
                            image: sprites.smoke.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                            custom_size: Some(Vec2::splat(26.0 + next_unit(&mut rng) * 10.0)),
                            color: Color::srgba(0.85, 0.95, 1.0, 0.78),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 0.85)),
                        Visibility::Hidden,
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame: 0,
                            frames: 13,
                            frame_time: 0.035,
                            delay,
                            elapsed: 0.0,
                            vel: Vec2::new(ox * 1.1, 34.0 + next_unit(&mut rng) * 22.0),
                        },
                    ));
                }
                // 14x electric blue sparks (`SparkBitBlueFire` / `SparkBitBlueFire 2`)
                // + terrain debris chunks.
                for i in 0..14 {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = next_unit(&mut rng) * std::f32::consts::TAU;
                    let spd = 120.0 + next_unit(&mut rng) * 140.0;
                    let img = if i % 2 == 0 {
                        sprites.spark_blue_1.clone()
                    } else {
                        sprites.spark_blue_2.clone()
                    };
                    let life = 0.35 + next_unit(&mut rng) * 0.45;
                    commands.spawn((
                        Sprite {
                            image: img,
                            custom_size: Some(Vec2::splat(3.5)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.5)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd + 55.0),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.5),
                            bounce: 0.5,
                        },
                    ));
                }
            }
            VfxEvent::ShellCasing { pos, facing } => {
                // `Brominator.FireWeapon`: ejected spinning brass minigun shells.
                if active_debris < MAX_DEBRIS {
                    active_debris += 1;
                    let life = 0.55 + next_unit(&mut rng) * 0.45;
                    commands.spawn((
                        Sprite {
                            image: sprites.shell_casing.clone(),
                            custom_size: Some(Vec2::new(4.0, 2.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.3)),
                        DebrisParticle {
                            vel: Vec2::new(
                                -facing * (35.0 + next_unit(&mut rng) * 45.0),
                                60.0 + next_unit(&mut rng) * 55.0,
                            ),
                            spin: (next_unit(&mut rng) * 2.0 - 1.0) * 24.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.2),
                            bounce: 0.45,
                        },
                    ));
                }
            }
            VfxEvent::RambroShellCasing { pos, facing } => {
                // Exact `Rambro.FireWeapon` + `MachineGunShell` (`Shrapnel.cs`):
                // CreateShrapnel(bulletShell, x - 15*dir, y + 3, 1, 30, 1, -80*dir, 170)
                // -> gravity 500 px/s², life 2.0..3.0 s, bounceM 0.4, 90° snap spin.
                if active_debris < MAX_DEBRIS {
                    active_debris += 1;
                    let life = 2.0 + next_unit(&mut rng);
                    let ang = next_unit(&mut rng) * std::f32::consts::TAU;
                    let ox = ang.cos();
                    let oy = ang.sin();
                    let vx = -facing * 80.0 + ox * 30.0;
                    let vy = 170.0 + oy * 30.0;
                    let spin_deg = -vx.signum() * (200.0 + next_unit(&mut rng) * 300.0);
                    commands.spawn((
                        Sprite {
                            image: sprites.shell_casing.clone(),
                            custom_size: Some(Vec2::new(3.0, 1.5)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 1.3)),
                        DebrisParticle {
                            vel: Vec2::new(vx, vy),
                            spin: spin_deg.to_radians(),
                            life,
                            max_life: life,
                            half: Vec2::splat(1.0),
                            bounce: 0.4,
                        },
                        RightAngleShrapnel {
                            angle: 0.0,
                            gravity: 500.0,
                        },
                    ));
                }
            }
            VfxEvent::RedWarningPulse { pos } => {
                // `Puff Warning Puff`: `puff_WarningRed Bigger` 32×32, 6 frames @ 0.025 s.
                commands.spawn((
                    Sprite {
                        image: sprites.red_warning.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.7)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 6,
                        frame_time: 0.025,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::RedWarningDiamond { pos, vel } => {
                let size = Vec2::splat(64.0);
                commands.spawn((
                    Sprite {
                        image: sprites.red_warning_diamond.clone(),
                        rect: Some(Rect::from_corners(Vec2::ZERO, size)),
                        custom_size: Some(size),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.7)),
                    AnimatedVfx {
                        frame_w: size.x,
                        frame_h: size.y,
                        start_frame: 0,
                        frames: 7,
                        frame_time: 0.025,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel,
                    },
                ));
            }
            VfxEvent::UndeadRise { pos } => {
                // `Undead Revive Warning Puff`: 32×64, 19 frames.
                let size = Vec2::new(32.0, 64.0);
                commands.spawn((
                    Sprite {
                        image: sprites.undead_puff.clone(),
                        rect: Some(Rect::from_corners(Vec2::ZERO, size)),
                        custom_size: Some(size),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 30.0, next_z(&mut seq, 2.65)),
                    AnimatedVfx {
                        frame_w: size.x,
                        frame_h: size.y,
                        start_frame: 0,
                        frames: 19,
                        frame_time: 0.0334,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::Magic { pos, vel } => {
                // `SummonMagicParticles`: 8×8, 16 frames in the life of the particle.
                let life = 0.5 + 0.2 * next_unit(&mut rng);
                commands.spawn((
                    Sprite {
                        image: sprites.magic.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.3)),
                    AnimatedVfx {
                        frame_w: 8.0,
                        frame_h: 8.0,
                        start_frame: 0,
                        frames: 16,
                        frame_time: life / 16.0,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel,
                    },
                    GridSheet { cols: 8 },
                ));
            }
            VfxEvent::SlimeTrail { pos } => {
                // `SlimeTrailParticles1` and `2`: 8×8, 16 frames in the life of the
                // particle.
                let look = usize::from(next_unit(&mut rng) > 0.5);
                let life = (0.4 + 0.1 * next_unit(&mut rng)) * 0.7;
                commands.spawn((
                    Sprite {
                        image: sprites.slime_trail[look].clone(),
                        rect: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.15)),
                    AnimatedVfx {
                        frame_w: 8.0,
                        frame_h: 8.0,
                        start_frame: 0,
                        frames: 16,
                        frame_time: life / 16.0,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                    GridSheet { cols: 4 },
                ));
            }
            VfxEvent::BackFlame { pos } | VfxEvent::ThroatFlame { pos } => {
                // `FlameBGParticles1` to `4`: 16×16, 16 frames in the life of the
                // particle, which rises from rest at 35 px/s².
                let look = ((next_unit(&mut rng) * 4.0) as usize).min(3);
                let life = 0.5 + 0.2 * next_unit(&mut rng);
                let z = match ev {
                    VfxEvent::ThroatFlame { .. } => crate::flame_worm::Z_WORM + 0.2,
                    _ => Z_BACK_FLAME,
                };
                commands.spawn((
                    Sprite {
                        image: sprites.back_flames[look].clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, z - Z_VFX)),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 16.0,
                        start_frame: 0,
                        frames: 16,
                        frame_time: life / 16.0,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new(0.0, 35.0 * life / 2.0),
                    },
                    GridSheet { cols: 4 },
                ));
            }
            VfxEvent::SlimePop { pos } => {
                // `ExplosionSlime Small`.
                commands.spawn((
                    Sprite {
                        image: sprites.slime_pop.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.3)),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 16.0,
                        start_frame: 0,
                        frames: 14,
                        frame_time: 0.0333,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::SlimeBlast { pos } => {
                // `ExplosionSlime`.
                commands.spawn((
                    Sprite {
                        image: sprites.slime_blast.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                        custom_size: Some(Vec2::splat(48.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 16.0, next_z(&mut seq, 2.3)),
                    AnimatedVfx {
                        frame_w: 64.0,
                        frame_h: 64.0,
                        start_frame: 0,
                        frames: 14,
                        frame_time: 0.0333,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::PuffRing { pos } | VfxEvent::PuffDisappear { pos } => {
                // Image, side, frames, and delay.
                let ring = |delay| (&sprites.puff_ring, 32.0, 8, delay);
                let puffs = if matches!(ev, VfxEvent::PuffRing { .. }) {
                    vec![ring(0.0)]
                } else {
                    vec![(&sprites.puff_disappear, 16.0, 14, 0.0), ring(0.25)]
                };
                for (image, side, frames, delay) in puffs {
                    commands.spawn((
                        Sprite {
                            image: image.clone(),
                            rect: Some(Rect::new(0.0, 0.0, side, side)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.3)),
                        if delay > 0.0 {
                            Visibility::Hidden
                        } else {
                            Visibility::Inherited
                        },
                        AnimatedVfx {
                            frame_w: side,
                            frame_h: side,
                            start_frame: 0,
                            frames,
                            frame_time: 0.0334,
                            delay,
                            elapsed: 0.0,
                            vel: Vec2::ZERO,
                        },
                    ));
                }
            }
            VfxEvent::Dots {
                color,
                pos,
                spread,
                force,
                vel,
                count,
            } => {
                for _ in 0..usize::from(count).min(MAX_DEBRIS.saturating_sub(active_debris)) {
                    active_debris += 1;
                    let way = Vec2::new(next_unit(&mut rng), next_unit(&mut rng)) * 2.0 - 1.0;
                    let at = pos + way * spread;
                    let life = 0.5 + 0.5 * next_unit(&mut rng);
                    let size = 1.0 + 0.5 * next_unit(&mut rng);
                    commands.spawn((
                        Sprite::from_color(color, Vec2::splat(size)),
                        Transform::from_xyz(at.x, at.y, next_z(&mut seq, 1.15)),
                        DebrisParticle {
                            vel: vel + way * force,
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(0.5),
                            bounce: 0.35,
                        },
                    ));
                }
            }
            VfxEvent::FlashBangPuff { pos } => {
                // `ExplosionPuffWhite` (`WhiteBallsExplosion`, 40×64, 21 frames @ 0.02223 s).
                commands.spawn((
                    Sprite {
                        image: sprites.flashbang_puff.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 40.0, 64.0)),
                        custom_size: Some(Vec2::new(40.0, 64.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 8.0, next_z(&mut seq, 2.65)),
                    AnimatedVfx {
                        frame_w: 40.0,
                        frame_h: 64.0,
                        start_frame: 0,
                        frames: 21,
                        frame_time: 0.02223,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::PlasmaTrail { pos } => {
                // Ellen Ripbro (`PlasmaBullet`, `MeshRenderer.m_Enabled = False`):
                // crisp cyan pulse-rifle tracer bolt + spark.
                if active_debris < MAX_DEBRIS {
                    active_debris += 1;
                    let life = 0.1 + next_unit(&mut rng) * 0.08;
                    commands.spawn((
                        Sprite {
                            image: sprites.spark_blue_1.clone(),
                            custom_size: Some(Vec2::new(8.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.3)),
                        DebrisParticle {
                            vel: Vec2::new(0.0, (next_unit(&mut rng) - 0.5) * 18.0),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.0),
                            bounce: 0.1,
                        },
                    ));
                }
            }
            VfxEvent::RocketSmoke { pos } => {
                // `Rocket.RunSmokeTrail`: billowing smoke puffs behind RPG / DrunkRocket / RemoteRocket.
                commands.spawn((
                    Sprite {
                        image: sprites.smoke.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(13.0 + next_unit(&mut rng) * 5.0)),
                        color: Color::srgba(0.95, 0.92, 0.85, 0.72),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 0.75)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 13,
                        frame_time: 0.028,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new((next_unit(&mut rng) * 2.0 - 1.0) * 14.0, 14.0),
                    },
                ));
            }
            VfxEvent::BloodBurst { pos, count, big } => {
                if let Some(s) = shake.as_deref_mut() {
                    s.add(if big { 0.38 } else { 0.16 });
                }
                let scale = if big { 1.35 } else { 1.0 };
                // Original `BloodSprayExplode1`: 8 frames of 32x32.
                commands.spawn((
                    Sprite {
                        image: sprites.blood_explode.clone(),
                        color: RED,
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0 * scale)),
                        flip_x: next_unit(&mut rng) > 0.5,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.6)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 8,
                        frame_time: 0.032,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                let gibs = if big { 7 } else { 4 };
                for i in 0..(count as usize + gibs) {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = std::f32::consts::PI * (0.08 + next_unit(&mut rng) * 0.84);
                    let spd = 80.0 + next_unit(&mut rng) * 185.0;
                    let is_gib = i < gibs;
                    // `FleshBitSmall1/2` (16x16 = 4x4 of 4x4), `FleshBitMedium1`
                    // (32x32 = 4x4 of 8x8), and `FleshBitSmall3` (8x8 = 4x4 of 2x2)
                    // are 4x4 gore animation sheets; slice one flying chunk cell
                    // from rows 0..2 instead of rendering the whole 16-cell sheet.
                    let col = ((next_unit(&mut rng) * 4.0) as usize).min(3) as f32;
                    let row = if next_unit(&mut rng) < 0.65 { 0.0 } else { 1.0 };
                    let (img, rect, sz) = if is_gib {
                        match i % 4 {
                            0 => (
                                sprites.flesh_bit_1.clone(),
                                Some(Rect::new(
                                    col * 4.0,
                                    row * 4.0,
                                    (col + 1.0) * 4.0,
                                    (row + 1.0) * 4.0,
                                )),
                                Vec2::splat(5.0),
                            ),
                            1 => (
                                sprites.flesh_bit_2.clone(),
                                Some(Rect::new(
                                    col * 4.0,
                                    row * 4.0,
                                    (col + 1.0) * 4.0,
                                    (row + 1.0) * 4.0,
                                )),
                                Vec2::splat(5.0),
                            ),
                            2 if big => (
                                sprites.flesh_bit_med.clone(),
                                Some(Rect::new(
                                    col * 8.0,
                                    row * 8.0,
                                    (col + 1.0) * 8.0,
                                    (row + 1.0) * 8.0,
                                )),
                                Vec2::splat(8.0),
                            ),
                            _ => (
                                sprites.flesh_bit.clone(),
                                Some(Rect::new(
                                    col * 2.0,
                                    row * 2.0,
                                    (col + 1.0) * 2.0,
                                    (row + 1.0) * 2.0,
                                )),
                                Vec2::splat(3.5),
                            ),
                        }
                    } else {
                        (sprites.blood_drop.clone(), None, Vec2::splat(3.5))
                    };
                    let life = 0.65 + next_unit(&mut rng) * 0.7;
                    commands.spawn((
                        Sprite {
                            image: img,
                            rect,
                            custom_size: Some(sz),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.2)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: if is_gib {
                                (next_unit(&mut rng) * 2.0 - 1.0) * 16.0
                            } else {
                                0.0
                            },
                            life,
                            max_life: life,
                            half: Vec2::splat(2.0),
                            bounce: if is_gib { 0.35 } else { 0.15 },
                        },
                    ));
                }
            }
            VfxEvent::GibSplat { pos, vel } => {
                // `TestVanDammeAnim.CreateGibEffects`: blood burst + flying spinning
                // flesh chunks (`FleshBitSmall1/2/3`, `FleshBitMedium1`) + blood fountain.
                if let Some(s) = shake.as_deref_mut() {
                    s.add(0.24);
                }
                commands.spawn((
                    Sprite {
                        image: sprites.blood_explode.clone(),
                        color: RED,
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(38.0)),
                        flip_x: next_unit(&mut rng) > 0.5,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.65)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 8,
                        frame_time: 0.032,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
                let gibs = 8usize;
                let drops = 18usize;
                for i in 0..(gibs + drops) {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let is_gib = i < gibs;
                    let ang = std::f32::consts::PI * (0.06 + next_unit(&mut rng) * 0.88);
                    let spd = if is_gib {
                        110.0 + next_unit(&mut rng) * 160.0
                    } else {
                        90.0 + next_unit(&mut rng) * 170.0
                    };
                    let col = ((next_unit(&mut rng) * 4.0) as usize).min(3) as f32;
                    let row = if next_unit(&mut rng) < 0.65 { 0.0 } else { 1.0 };
                    let (img, rect, sz) = if is_gib {
                        match i % 4 {
                            0 => (
                                sprites.flesh_bit_1.clone(),
                                Some(Rect::new(
                                    col * 4.0,
                                    row * 4.0,
                                    (col + 1.0) * 4.0,
                                    (row + 1.0) * 4.0,
                                )),
                                Vec2::splat(5.0),
                            ),
                            1 => (
                                sprites.flesh_bit_2.clone(),
                                Some(Rect::new(
                                    col * 4.0,
                                    row * 4.0,
                                    (col + 1.0) * 4.0,
                                    (row + 1.0) * 4.0,
                                )),
                                Vec2::splat(5.0),
                            ),
                            2 => (
                                sprites.flesh_bit_med.clone(),
                                Some(Rect::new(
                                    col * 8.0,
                                    row * 8.0,
                                    (col + 1.0) * 8.0,
                                    (row + 1.0) * 8.0,
                                )),
                                Vec2::splat(8.0),
                            ),
                            _ => (
                                sprites.flesh_bit.clone(),
                                Some(Rect::new(
                                    col * 2.0,
                                    row * 2.0,
                                    (col + 1.0) * 2.0,
                                    (row + 1.0) * 2.0,
                                )),
                                Vec2::splat(3.5),
                            ),
                        }
                    } else {
                        (sprites.blood_drop.clone(), None, Vec2::splat(3.8))
                    };
                    let life = if is_gib {
                        1.2 + next_unit(&mut rng) * 1.0
                    } else {
                        0.7 + next_unit(&mut rng) * 0.7
                    };
                    commands.spawn((
                        Sprite {
                            image: img,
                            rect,
                            custom_size: Some(sz),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.25)),
                        DebrisParticle {
                            vel: Vec2::new(
                                ang.cos() * spd + vel.x * 0.35,
                                ang.sin() * spd + vel.y.abs() * 0.12,
                            ),
                            spin: if is_gib {
                                (next_unit(&mut rng) * 2.0 - 1.0) * 18.0
                            } else {
                                0.0
                            },
                            life,
                            max_life: life,
                            half: if is_gib {
                                Vec2::splat(2.5)
                            } else {
                                Vec2::splat(1.8)
                            },
                            bounce: if is_gib { 0.38 } else { 0.18 },
                        },
                    ));
                }
            }
            VfxEvent::BloodDrop { pos, vel } => {
                if active_debris < MAX_DEBRIS {
                    active_debris += 1;
                    let life = 0.35 + next_unit(&mut rng) * 0.3;
                    commands.spawn((
                        Sprite {
                            image: sprites.blood_drop.clone(),
                            custom_size: Some(Vec2::splat(3.5)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.15)),
                        DebrisParticle {
                            vel: vel
                                + Vec2::new(
                                    (next_unit(&mut rng) * 2.0 - 1.0) * 30.0,
                                    10.0 + next_unit(&mut rng) * 25.0,
                                ),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.5),
                            bounce: 0.15,
                        },
                    ));
                }
            }
            VfxEvent::WoodDebris { pos } => {
                // `BridgeBlock.EffectsCollapse`: `CreateWoodParticles(X, Y, 24, 9f, 20f, ...)`.
                for _ in 0..20 {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ox = (next_unit(&mut rng) * 2.0 - 1.0) * 9.0;
                    let oy = (next_unit(&mut rng) * 2.0 - 1.0) * 6.0;
                    let ang = std::f32::consts::PI * (0.10 + next_unit(&mut rng) * 0.80);
                    let spd = 65.0 + next_unit(&mut rng) * 135.0;
                    let life = 0.6 + next_unit(&mut rng) * 0.55;
                    commands.spawn((
                        Sprite {
                            image: sprites.wood_shrapnel.clone(),
                            custom_size: Some(Vec2::new(6.5 + next_unit(&mut rng) * 2.5, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 1.3)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: (next_unit(&mut rng) * 2.0 - 1.0) * 16.0,
                            life,
                            max_life: life,
                            half: Vec2::new(3.0, 2.0),
                            bounce: 0.4,
                        },
                    ));
                }
            }
            VfxEvent::Scrap { pos } => {
                for i in 0..14.min(MAX_DEBRIS.saturating_sub(active_debris)) {
                    active_debris += 1;
                    let (x0, x1, w) = METAL_SHARDS[i % METAL_SHARDS.len()];
                    let way = Vec2::new(next_unit(&mut rng), next_unit(&mut rng)) * 2.0 - 1.0;
                    let at = pos + way * 8.0;
                    let life = 0.65 + next_unit(&mut rng) * 0.55;
                    commands.spawn((
                        Sprite {
                            image: sprites.metal_shrapnel.clone(),
                            rect: Some(Rect::new(x0, 0.0, x1, 4.0)),
                            custom_size: Some(Vec2::new(w, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(at.x, at.y, next_z(&mut seq, 1.3)),
                        DebrisParticle {
                            vel: way * 65.0 + Vec2::new(0.0, 50.0),
                            spin: way.x * 16.0,
                            life,
                            max_life: life,
                            half: Vec2::new(2.5, 2.0),
                            bounce: 0.45,
                        },
                    ));
                }
            }
            VfxEvent::CageDebris { pos } => {
                // `Cage` (`BigBlock.EffectsDestroyed`): bursts iron bar/plate
                // shards sliced from `Metal Shapnel.png` (32x4 strip) plus a
                // few `WoodShrpnell.png` (8x4) splinters from the wooden base.
                for i in 0..11 {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ang = std::f32::consts::PI * (0.08 + next_unit(&mut rng) * 0.84);
                    let spd = 75.0 + next_unit(&mut rng) * 145.0;
                    let life = 0.65 + next_unit(&mut rng) * 0.55;
                    let off = Vec2::new(
                        (next_unit(&mut rng) * 2.0 - 1.0) * 12.0,
                        (next_unit(&mut rng) * 2.0 - 1.0) * 10.0,
                    );
                    if i < 8 {
                        let (x0, x1, w) = METAL_SHARDS[i % METAL_SHARDS.len()];
                        commands.spawn((
                            Sprite {
                                image: sprites.metal_shrapnel.clone(),
                                rect: Some(Rect::new(x0, 0.0, x1, 4.0)),
                                custom_size: Some(Vec2::new(w, 4.0)),
                                ..default()
                            },
                            Transform::from_xyz(
                                pos.x + off.x,
                                pos.y + off.y,
                                next_z(&mut seq, 1.3),
                            ),
                            DebrisParticle {
                                vel: Vec2::new(ang.cos() * spd, ang.sin() * spd + 20.0),
                                spin: (next_unit(&mut rng) * 2.0 - 1.0) * 16.0,
                                life,
                                max_life: life,
                                half: Vec2::new(2.5, 2.0),
                                bounce: 0.45,
                            },
                        ));
                    } else {
                        commands.spawn((
                            Sprite {
                                image: sprites.wood_shrapnel.clone(),
                                custom_size: Some(Vec2::new(8.0, 4.0)),
                                ..default()
                            },
                            Transform::from_xyz(pos.x + off.x, pos.y - 10.0, next_z(&mut seq, 1.3)),
                            DebrisParticle {
                                vel: Vec2::new(ang.cos() * spd * 0.85, ang.sin() * spd * 0.85),
                                spin: (next_unit(&mut rng) * 2.0 - 1.0) * 14.0,
                                life,
                                max_life: life,
                                half: Vec2::new(3.0, 2.0),
                                bounce: 0.35,
                            },
                        ));
                    }
                }
            }
            VfxEvent::Bits {
                bits,
                pos,
                spread,
                force,
                vel,
            } => {
                for (i, bit) in bits.cells().iter().enumerate() {
                    let count = match (bits, i) {
                        (Bits::Leaf, 0) => 3,
                        (Bits::Leaf | Bits::Rubble | Bits::HellRubble, _) => 4,
                        (Bits::Trash, _) => 3,
                        (Bits::Web, _) => 19,
                        (Bits::Metal, _) => 12,
                        (Bits::AlienDirt, _) => 6,
                        (Bits::Flesh | Bits::AlienCage | Bits::Grass | Bits::DryGrass, _) => 1,
                        (Bits::GrassLeaf | Bits::DryGrassLeaf, i) => i + 1,
                        // `SkullsBlock.GetSkullSpawnNumber`.
                        (Bits::Skull, _) => {
                            let (fewest, kinds) = match active_debris {
                                0..=64 => (2, 3.0),
                                65..=128 => (1, 3.0),
                                _ => (0, 2.0),
                            };
                            fewest + (next_unit(&mut rng) * kinds) as usize
                        }
                        _ => 7,
                    };
                    for _ in 0..count {
                        if active_debris >= MAX_DEBRIS {
                            break;
                        }
                        active_debris += 1;
                        let mut unit = || next_unit(&mut rng);
                        // `Random.insideUnitSphere`.
                        let aside = Vec3::new(unit(), unit(), unit()) * 2.0 - 1.0;
                        let aside = aside.clamp_length_max(1.0).truncate();
                        let vel = vel + aside * force;
                        let at = (pos + aside * spread).extend(next_z(&mut seq, 1.3));
                        throw_bit(&mut commands, &sprites.bits, (bits, bit), at, vel, &mut rng);
                    }
                }
            }
            VfxEvent::Bit {
                bits,
                kind,
                pos,
                vel,
            } => {
                if active_debris < MAX_DEBRIS {
                    active_debris += 1;
                    let look = (bits, &bits.cells()[kind]);
                    let at = pos.extend(next_z(&mut seq, 1.3));
                    throw_bit(&mut commands, &sprites.bits, look, at, vel, &mut rng);
                }
            }
            VfxEvent::TileChip { pos, wood, count } => {
                // `count >= 5` marks a full tile break (`Block.EffectsDestroyed` -> 20-24
                // particles); `count <= 4` marks bullet/melee chipping (`CreateDirtParticles`).
                let burst = if count >= 5 {
                    20usize
                } else {
                    (count as usize).max(3)
                };
                for i in 0..burst {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let ox = (next_unit(&mut rng) * 2.0 - 1.0) * 5.0;
                    let oy = (next_unit(&mut rng) * 2.0 - 1.0) * 5.0;
                    let ang = std::f32::consts::PI * (0.08 + next_unit(&mut rng) * 0.84);
                    let spd = 55.0 + next_unit(&mut rng) * 135.0;
                    let life = 0.35 + next_unit(&mut rng) * 0.45;
                    let (img, rect, sz) = if wood {
                        (sprites.wood_shrapnel.clone(), None, Vec2::new(7.0, 3.5))
                    } else if i % 3 == 0 {
                        (sprites.dirt_bit_dot.clone(), None, Vec2::splat(2.5))
                    } else {
                        let col = ((next_unit(&mut rng) * 4.0) as usize).min(3) as f32;
                        let row = if next_unit(&mut rng) < 0.65 { 0.0 } else { 1.0 };
                        let sheet = if i % 2 == 0 {
                            sprites.dirt_bit_1.clone()
                        } else {
                            sprites.dirt_bit_2.clone()
                        };
                        (
                            sheet,
                            Some(Rect::new(
                                col * 4.0,
                                row * 4.0,
                                (col + 1.0) * 4.0,
                                (row + 1.0) * 4.0,
                            )),
                            Vec2::splat(4.2),
                        )
                    };
                    commands.spawn((
                        Sprite {
                            image: img,
                            rect,
                            custom_size: Some(sz),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 1.35)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            spin: (next_unit(&mut rng) * 2.0 - 1.0) * 16.0,
                            life,
                            max_life: life,
                            half: sz * 0.4,
                            bounce: 0.35,
                        },
                    ));
                }
            }
            VfxEvent::MuzzleFlash { pos, facing } => {
                if let Some(s) = shake.as_deref_mut() {
                    s.add(0.045);
                }
                commands.spawn((
                    Sprite {
                        image: sprites.muzzle_flash.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        flip_x: facing < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(pos.x + facing * 3.0, pos.y, next_z(&mut seq, 2.5)),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 16.0,
                        start_frame: 0,
                        frames: 4,
                        frame_time: 0.018,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::AlertBubble { pos } => {
                // Original `ExclamationMark2`: 17 frames of 32x32 rising above head.
                commands.spawn((
                    Sprite {
                        image: sprites.exclamation.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(28.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 2.8)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 17,
                        frame_time: 0.036,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new(0.0, 10.0),
                    },
                ));
            }
            VfxEvent::QuestionBubble { whom, over } => {
                // `QuestionMark2`: it appears, rests on frame 8, and disappears.
                const FRAME: f32 = 0.0334;
                const RISE: f32 = 9.0 * FRAME;
                const REST: f32 = 0.5;
                if commands.get_entity(whom).is_err() {
                    continue;
                }
                for (start_frame, frames, frame_time, delay) in [
                    (0, 9, FRAME, 0.0),
                    (8, 1, REST, RISE),
                    (9, 6, FRAME, RISE + REST),
                ] {
                    commands.spawn((
                        ChildOf(whom),
                        Sprite {
                            image: sprites.question.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, over, 2.0),
                        if delay > 0.0 {
                            Visibility::Hidden
                        } else {
                            Visibility::Inherited
                        },
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame,
                            frames,
                            frame_time,
                            delay,
                            elapsed: 0.0,
                            vel: Vec2::ZERO,
                        },
                    ));
                }
            }
            VfxEvent::BodyFlame { pos } => {
                // `FlickerFader`: `Flame3`, `Flame2` or `Flame1`.
                let kind = ((next_unit(&mut rng) * 3.0) as usize).min(2);
                let frames = if kind == 0 { 9 } else { 10 };
                commands.spawn((
                    Sprite {
                        image: sprites.body_flames[kind].clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 8.0, next_z(&mut seq, 2.1)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames,
                        frame_time: 0.0334,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::FlamePuff { pos } => {
                // Original `FlamePuff1`: 16 frames of 16x16 rising flame.
                commands.spawn((
                    Sprite {
                        image: sprites.flame_puff.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        flip_x: next_unit(&mut rng) > 0.5,
                        ..default()
                    },
                    Transform::from_xyz(
                        pos.x + (next_unit(&mut rng) * 2.0 - 1.0) * 4.0,
                        pos.y,
                        next_z(&mut seq, 2.1),
                    ),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 16.0,
                        start_frame: 0,
                        frames: 16,
                        frame_time: 0.024,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new((next_unit(&mut rng) * 2.0 - 1.0) * 14.0, 34.0),
                    },
                ));
            }
            VfxEvent::BarrelSparks { pos } => {
                // Fizzing sparks + warning smoke on ignited/damaged barrels.
                commands.spawn((
                    Sprite {
                        image: sprites.spark_particle.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(14.0)),
                        ..default()
                    },
                    Transform::from_xyz(
                        pos.x + (next_unit(&mut rng) * 2.0 - 1.0) * 5.0,
                        pos.y + 6.0,
                        next_z(&mut seq, 2.3),
                    ),
                    AnimatedVfx {
                        frame_w: 16.0,
                        frame_h: 16.0,
                        start_frame: 0,
                        frames: 4,
                        frame_time: 0.035,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new((next_unit(&mut rng) * 2.0 - 1.0) * 35.0, 52.0),
                    },
                ));
                commands.spawn((
                    Sprite {
                        image: sprites.smoke.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        color: Color::srgba(1.0, 0.9, 0.75, 0.75),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 8.0, next_z(&mut seq, 1.0)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 13,
                        frame_time: 0.03,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new((next_unit(&mut rng) * 2.0 - 1.0) * 10.0, 28.0),
                    },
                ));
            }
            VfxEvent::CeilingDebris { pos, stone } => {
                // Falling rock/dirt chunks + dust puff when an overhead block crumbles.
                commands.spawn((
                    Sprite {
                        image: sprites.smoke.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(20.0)),
                        color: Color::srgba(0.8, 0.75, 0.65, 0.65),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y - 4.0, next_z(&mut seq, 0.9)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 13,
                        frame_time: 0.032,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new(0.0, -14.0),
                    },
                ));
                // `Block.EffectsCollapse`: `CreateDirtParticles(X, Y, 20, 5f, 50f, 0f, 0f)` ->
                // 8 dust dots + 9 4x4 dirt clods + 3 heavy boulder chunks per crumbling tile!
                for i in 0..20 {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let is_heavy = i < 3;
                    let is_dot = i >= 12;
                    let (img, rect, sz) = if is_heavy {
                        let cell = ((next_unit(&mut rng) * 16.0) as usize).min(15);
                        let gx = (cell % 4) as f32 * 8.0;
                        let gy = (cell / 4) as f32 * 8.0;
                        (
                            sprites.boulder_gibs.clone(),
                            Some(Rect::new(gx, gy, gx + 8.0, gy + 8.0)),
                            Vec2::splat(if stone { 7.5 } else { 6.0 }),
                        )
                    } else if is_dot {
                        (sprites.dirt_bit_dot.clone(), None, Vec2::splat(2.5))
                    } else {
                        let col = ((next_unit(&mut rng) * 4.0) as usize).min(3) as f32;
                        let row = if next_unit(&mut rng) < 0.65 { 0.0 } else { 1.0 };
                        let sheet = if i % 2 == 0 {
                            sprites.dirt_bit_1.clone()
                        } else {
                            sprites.dirt_bit_2.clone()
                        };
                        (
                            sheet,
                            Some(Rect::new(
                                col * 4.0,
                                row * 4.0,
                                (col + 1.0) * 4.0,
                                (row + 1.0) * 4.0,
                            )),
                            Vec2::splat(4.5),
                        )
                    };
                    let life = if is_dot {
                        0.45 + next_unit(&mut rng) * 0.40
                    } else {
                        0.60 + next_unit(&mut rng) * 0.55
                    };
                    commands.spawn((
                        Sprite {
                            image: img,
                            rect,
                            custom_size: Some(sz),
                            color: if stone && !is_heavy {
                                Color::srgb(0.68, 0.70, 0.74)
                            } else {
                                Color::WHITE
                            },
                            ..default()
                        },
                        Transform::from_xyz(
                            pos.x + (next_unit(&mut rng) * 2.0 - 1.0) * 6.0,
                            pos.y + (next_unit(&mut rng) * 2.0 - 1.0) * 5.0 - 2.0,
                            next_z(&mut seq, 1.45),
                        ),
                        DebrisParticle {
                            vel: Vec2::new(
                                (next_unit(&mut rng) * 2.0 - 1.0)
                                    * if is_dot { 70.0 } else { 55.0 },
                                -10.0 - next_unit(&mut rng) * 65.0,
                            ),
                            spin: if is_dot {
                                0.0
                            } else {
                                (next_unit(&mut rng) * 2.0 - 1.0) * 15.0
                            },
                            life,
                            max_life: life,
                            half: sz * 0.4,
                            bounce: 0.35,
                        },
                    ));
                }
            }
            VfxEvent::PinkPlumes { pos } => {
                // `GrenadeAirstrike.MakeEffects` (`callInTank = true`): rising pink signal smoke.
                for _ in 0..18 {
                    let ox = (next_unit(&mut rng) * 2.0 - 1.0) * 6.0;
                    let oy = next_unit(&mut rng) * 5.0;
                    let vy = 18.0 + next_unit(&mut rng) * 28.0;
                    let vx = (next_unit(&mut rng) * 2.0 - 1.0) * 16.0;
                    let sz = 12.0 + next_unit(&mut rng) * 12.0;
                    commands.spawn((
                        Sprite {
                            image: sprites.smoke.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                            custom_size: Some(Vec2::splat(sz)),
                            color: Color::srgba(1.0, 0.42, 0.78, 0.85),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(&mut seq, 1.35)),
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame: 0,
                            frames: 13,
                            frame_time: 0.04,
                            delay: next_unit(&mut rng) * 0.12,
                            elapsed: 0.0,
                            vel: Vec2::new(vx, vy),
                        },
                    ));
                }
            }
            VfxEvent::ExplosionRangePop { pos, radius } => {
                let diam = (radius * 1.4).max(32.0);
                commands.spawn((
                    Sprite {
                        image: sprites.explosion_large.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                        custom_size: Some(Vec2::splat(diam)),
                        color: Color::srgba(1.0, 0.85, 0.55, 0.82),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(&mut seq, 1.6)),
                    AnimatedVfx {
                        frame_w: 64.0,
                        frame_h: 64.0,
                        start_frame: 0,
                        frames: 14,
                        frame_time: 0.018,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
            VfxEvent::LaserBeam {
                start,
                end,
                width,
                color,
            } => {
                let delta = end - start;
                let len = delta.length();
                if len > 0.5 && width > 0.05 {
                    let mid = (start + end) * 0.5;
                    let angle = delta.y.atan2(delta.x);
                    let rot = Quat::from_rotation_z(angle);
                    commands.spawn((
                        Sprite {
                            color,
                            custom_size: Some(Vec2::new(len, width)),
                            ..default()
                        },
                        Transform {
                            translation: Vec3::new(mid.x, mid.y, next_z(&mut seq, 2.1)),
                            rotation: rot,
                            ..default()
                        },
                        BeamFade {
                            life: 0.045,
                            max_life: 0.045,
                        },
                    ));
                    commands.spawn((
                        Sprite {
                            color: Color::srgba(1.0, 0.85, 0.85, color.alpha()),
                            custom_size: Some(Vec2::new(len, (width * 0.4).max(1.0))),
                            ..default()
                        },
                        Transform {
                            translation: Vec3::new(mid.x, mid.y, next_z(&mut seq, 2.12)),
                            rotation: rot,
                            ..default()
                        },
                        BeamFade {
                            life: 0.045,
                            max_life: 0.045,
                        },
                    ));
                }
            }
            VfxEvent::EvilSpunk { pos, count } => {
                // `Satan.ShootOffEvilSpunk` + `EvilParticle`: rising dark
                // demonic smoke wisps & glowing crimson embers.
                for _ in 0..count {
                    commands.spawn((
                        Sprite {
                            image: sprites.smoke.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                            custom_size: Some(Vec2::splat(18.0 + next_unit(&mut rng) * 8.0)),
                            color: Color::srgba(0.16, 0.03, 0.12, 0.85),
                            flip_x: next_unit(&mut rng) > 0.5,
                            ..default()
                        },
                        Transform::from_xyz(
                            pos.x + (next_unit(&mut rng) * 2.0 - 1.0) * 10.0,
                            pos.y + next_unit(&mut rng) * 8.0,
                            next_z(&mut seq, 1.8),
                        ),
                        AnimatedVfx {
                            frame_w: 32.0,
                            frame_h: 32.0,
                            start_frame: 0,
                            frames: 13,
                            frame_time: 0.042,
                            delay: 0.0,
                            elapsed: 0.0,
                            vel: Vec2::new(
                                (next_unit(&mut rng) * 2.0 - 1.0) * 28.0,
                                36.0 + next_unit(&mut rng) * 44.0,
                            ),
                        },
                    ));
                    if active_debris < MAX_DEBRIS {
                        active_debris += 1;
                        let life = 0.45 + next_unit(&mut rng) * 0.4;
                        commands.spawn((
                            Sprite {
                                image: sprites.blood_drop.clone(),
                                custom_size: Some(Vec2::splat(3.5)),
                                color: Color::srgb(0.85, 0.08, 0.25),
                                ..default()
                            },
                            Transform::from_xyz(pos.x, pos.y + 4.0, next_z(&mut seq, 1.85)),
                            DebrisParticle {
                                vel: Vec2::new(
                                    (next_unit(&mut rng) * 2.0 - 1.0) * 75.0,
                                    55.0 + next_unit(&mut rng) * 85.0,
                                ),
                                spin: 0.0,
                                life,
                                max_life: life,
                                half: Vec2::splat(1.5),
                                bounce: 0.2,
                            },
                        ));
                    }
                }
            }
        }
    }
}

/// Advances active sprite-sheet VFX and ballistic debris particles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_vfx(
    mut commands: Commands,
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    sprites: Option<Res<VfxSprites>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    mut anims: Query<(
        Entity,
        &mut AnimatedVfx,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
        Option<&GridSheet>,
        Has<PuffDrag>,
    )>,
    mut debris: Query<
        (
            Entity,
            &mut DebrisParticle,
            &mut Sprite,
            &mut Transform,
            Option<&mut RightAngleShrapnel>,
            Option<&mut PlumeTrail>,
            Option<&mut Leaf>,
        ),
        (Without<AnimatedVfx>, Without<BeamFade>),
    >,
    mut beams: Query<(Entity, &mut BeamFade, &mut Sprite), Without<AnimatedVfx>>,
    mut seq: Local<u32>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    for (entity, mut beam, mut sprite) in &mut beams {
        beam.life -= dt;
        if beam.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        let a = (beam.life / beam.max_life).clamp(0.0, 1.0);
        sprite.color = sprite.color.with_alpha(a);
    }

    for (entity, mut vfx, mut sprite, mut tf, mut vis, grid_sheet, drag) in &mut anims {
        if vfx.delay > 0.0 {
            vfx.delay -= dt;
            if vfx.delay <= 0.0 {
                *vis = Visibility::Inherited;
            }
            continue;
        }
        *vis = Visibility::Inherited;
        vfx.elapsed += dt;
        tf.translation.x += vfx.vel.x * dt;
        tf.translation.y += vfx.vel.y * dt;
        if drag {
            vfx.vel *= 1.0 - PUFF_DRAG * dt;
        }
        let frame = (vfx.elapsed / vfx.frame_time) as usize;
        if frame >= vfx.frames {
            commands.entity(entity).try_despawn();
            continue;
        }
        let idx = vfx.start_frame + frame;
        let (col, row) = if let Some(gs) = grid_sheet
            && gs.cols > 0
        {
            ((idx % gs.cols) as f32, (idx / gs.cols) as f32)
        } else {
            (idx as f32, 0.0)
        };
        sprite.rect = Some(Rect::new(
            col * vfx.frame_w,
            row * vfx.frame_h,
            (col + 1.0) * vfx.frame_w,
            (row + 1.0) * vfx.frame_h,
        ));
    }

    for (entity, mut p, mut sprite, mut tf, mut shrapnel, mut plume, leaf) in &mut debris {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        let gravity = shrapnel
            .as_deref()
            .map(|s| s.gravity)
            .unwrap_or(DEBRIS_GRAVITY);
        p.vel.y -= gravity * dt;
        let is_leaf = leaf.is_some();
        if let Some(mut leaf) = leaf {
            leaf.sway(&mut p.vel, dt);
        }
        let prev = tf.translation.truncate();
        let mut next = prev + p.vel * dt;
        if let Some(grid) = grid.as_deref() {
            if is_leaf && collides_solid_centered(grid, next, p.half) {
                commands.entity(entity).try_despawn();
                continue;
            }
            if collides_solid_centered(grid, Vec2::new(next.x, prev.y), p.half) {
                p.vel.x = -p.vel.x * p.bounce;
                next.x = prev.x;
            }
            if collides_solid_centered(grid, Vec2::new(next.x, next.y), p.half) {
                p.vel.y = -p.vel.y * p.bounce;
                p.vel.x *= 0.65;
                if p.vel.y.abs() < 24.0 {
                    p.vel.y = 0.0;
                    p.spin = 0.0;
                }
                next.y = prev.y;
            }
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if let Some(pl) = plume.as_deref_mut() {
            pl.timer -= dt;
            if pl.timer <= 0.0
                && let Some(sp) = sprites.as_deref()
            {
                pl.timer = pl.interval;
                commands.spawn((
                    Sprite {
                        image: sp.plume_puff.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
                        custom_size: Some(Vec2::splat(11.0)),
                        ..default()
                    },
                    Transform::from_xyz(next.x, next.y, next_z(&mut seq, 1.95)),
                    AnimatedVfx {
                        frame_w: 8.0,
                        frame_h: 8.0,
                        start_frame: 0,
                        frames: 16,
                        frame_time: 0.025,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new(0.0, 14.0),
                    },
                    GridSheet { cols: 4 },
                ));
            }
        }
        if let Some(s) = shrapnel.as_deref_mut() {
            s.angle += p.spin * dt;
            let snapped =
                (s.angle / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
            tf.rotation = Quat::from_rotation_z(snapped);
        } else if p.spin != 0.0 {
            tf.rotate_z(p.spin * dt);
        }
        let fade = (p.life / (p.max_life * 0.35)).clamp(0.0, 1.0);
        sprite.color.set_alpha(fade);
    }
}

/// Drifting bioluminescent hive spores in Alien missions. Fire and smoke come
/// from the doodads of the level (`hell_air`).
#[allow(clippy::too_many_arguments)]
pub fn update_biome_ambience(
    mut commands: Commands,
    time: Res<Time>,
    level: Option<Res<crate::level::LevelData>>,
    sprites: Option<Res<VfxSprites>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    cam_q: Query<&Transform, With<ParallaxCamera>>,
    mut timer: Local<f32>,
    mut rng: Local<u64>,
    mut seq: Local<u32>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let (Some(level), Some(sprites)) = (level, sprites) else {
        return;
    };
    if level.biome_theme() == crate::level::BiomeTheme::Hell || !level.has_alien_content() {
        return;
    }
    let Ok(cam) = cam_q.single() else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    *timer -= dt;
    if *timer > 0.0 {
        return;
    }
    *timer = 0.18;
    if *rng == 0 {
        *rng = 0xB10E_E4B3_9F11_7733;
    }
    let mut unit = || -> f32 {
        *rng = rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((*rng >> 40) as f32) / ((1u32 << 24) as f32)
    };
    let cx = cam.translation.x;
    let cy = cam.translation.y;
    let x = cx + (unit() * 2.0 - 1.0) * VIEW_HALF_WIDTH * cam.scale.x;
    let y = cy + (unit() * 220.0 - 125.0) * cam.scale.y;
    let color = Color::srgba(0.45, 1.0, 0.38, 0.72);
    let size = 2.0 + unit() * 1.8;
    let vel = Vec2::new((unit() - 0.5) * 18.0, 10.0 + unit() * 14.0);
    let life = 1.8 + unit() * 1.2;
    commands.spawn((
        Sprite {
            image: sprites.spark_particle.clone(),
            color,
            custom_size: Some(Vec2::splat(size)),
            ..default()
        },
        Transform::from_xyz(x, y, next_z(&mut seq, 2.4)),
        AnimatedVfx {
            frame_w: 8.0,
            frame_h: 8.0,
            start_frame: 0,
            frames: 1,
            frame_time: life,
            delay: 0.0,
            elapsed: 0.0,
            vel,
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn test_sprites() -> VfxSprites {
        VfxSprites::default()
    }

    #[test]
    fn camera_shake_adds_trauma_and_decays_to_zero() {
        let mut shake = CameraShake::default();
        shake.add(0.8);
        let first = shake.step(1.0 / 60.0);
        assert!(
            first.length() > 0.5,
            "shake produces visible offset: {first:?}"
        );
        for _ in 0..60 {
            shake.step(1.0 / 60.0);
        }
        assert_eq!(shake.trauma, 0.0);
        assert_eq!(shake.step(1.0 / 60.0), Vec2::ZERO);
    }

    /// Spawns one dust event and returns the app after its first frame.
    fn dust_app(ev: VfxEvent) -> App {
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(test_sprites());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                spawn_vfx,
                update_vfx,
            )
                .chain(),
        );
        app.world_mut()
            .resource_mut::<Messages<VfxEvent>>()
            .write(ev);
        app.update();
        app
    }

    fn dust_sprite(app: &mut App) -> Option<(Sprite, Vec3)> {
        let mut q = app
            .world_mut()
            .query_filtered::<(&Sprite, &Transform), With<AnimatedVfx>>();
        q.iter(app.world())
            .next()
            .map(|(s, tf)| (s.clone(), tf.translation))
    }

    #[test]
    fn dust_uses_the_prefab_cells_offsets_and_lifetimes() {
        let feet = Vec2::new(100.0, 8.0);
        // (kind, cell side, prefab offset y, frames x rate)
        for (kind, side, offset_y, life) in [
            (DustKind::Foot, 8.0, 0.0, 8.0 * 0.0334),
            (DustKind::Jump, 16.0, 8.0, 8.0 * 0.045),
            (DustKind::Land, 32.0, 16.0, 12.0 * 0.033),
            (DustKind::Dash, 32.0, 16.0, 12.0 * 0.0334),
        ] {
            let mut app = dust_app(VfxEvent::Dust {
                kind,
                pos: feet,
                vel: Vec2::ZERO,
                flip: true,
                bloody: false,
            });
            let (sprite, pos) = dust_sprite(&mut app).expect("dust sprite");
            assert_eq!(sprite.custom_size, Some(Vec2::splat(side)), "{kind:?}");
            assert_eq!(pos.truncate(), feet + Vec2::new(0.0, offset_y), "{kind:?}");
            assert!(sprite.flip_x);
            // The blocks hide the dust below their top edge.
            assert!(pos.z < crate::terrain::Z_TERRAIN && pos.z > crate::terrain::Z_BACKWALL);
            let steps = (life * 60.0) as usize;
            for _ in 0..steps - 2 {
                app.update();
            }
            assert!(dust_sprite(&mut app).is_some(), "{kind:?} ended early");
            for _ in 0..4 {
                app.update();
            }
            assert!(dust_sprite(&mut app).is_none(), "{kind:?} stays");
        }
    }

    #[test]
    fn the_air_dash_poof_turns_with_its_drift() {
        // `CreateAirDashPoofEffect`: (velocity, flip, quarter turns).
        for (vel, flip, turns) in [
            (Vec2::new(100.0, 0.0), false, 0.0),
            (Vec2::new(-100.0, 0.0), true, 0.0),
            (Vec2::new(0.0, -100.0), false, 1.0),
        ] {
            let mut app = dust_app(VfxEvent::AirDashPoof {
                pos: Vec2::ZERO,
                vel,
            });
            let mut q = app
                .world_mut()
                .query_filtered::<&Transform, With<AnimatedVfx>>();
            let angle = q
                .single(app.world())
                .unwrap()
                .rotation
                .to_euler(EulerRot::ZYX);
            assert!((angle.0 - turns * FRAC_PI_2).abs() < 0.001);
            let (sprite, _) = dust_sprite(&mut app).unwrap();
            assert_eq!(sprite.flip_x, flip);
            assert_eq!(sprite.custom_size, Some(Vec2::splat(32.0)));
            // 9 frames of 0.0334 s with the drag of a `Puff`.
            let mut last = Vec3::ZERO;
            let mut frames = 1;
            while let Some((_, at)) = dust_sprite(&mut app) {
                last = at;
                frames += 1;
                app.update();
            }
            assert!((18..=20).contains(&frames), "{frames} frames");
            let drift = last.truncate().dot(vel.normalize());
            assert!((5.5..7.5).contains(&drift), "{drift} px");
        }
    }

    #[test]
    fn dust_has_the_prefab_tint_and_turns_red_for_skinless_mooks() {
        for (bloody, rest) in [(false, 1.732), (true, 0.0)] {
            let mut app = dust_app(foot_dust(Vec2::ZERO, Vec2::ZERO, bloody));
            let c = dust_sprite(&mut app).unwrap().0.color.to_srgba();
            // The shader doubles `_TintColor` = (0.866, 0.866, 0.866, 0.3176).
            assert!((c.red - 1.732).abs() < 0.001, "{c:?}");
            assert!((c.green - rest).abs() < 0.001 && (c.blue - rest).abs() < 0.001);
            assert!((c.alpha - 0.635).abs() < 0.001, "{c:?}");
        }
    }

    #[test]
    fn sweat_flies_up_and_falls_with_the_drip_gravity() {
        let feet = Vec2::new(100.0, 8.0);
        for _ in 0..8 {
            let mut app = dust_app(VfxEvent::Sweat {
                pos: feet + Vec2::new(0.0, 10.0),
                vel: Vec2::new(100.0, 0.0),
            });
            let mut q = app
                .world_mut()
                .query::<(&DebrisParticle, &Transform, &Sprite)>();
            let (drop, tf, sprite) = q.single(app.world()).unwrap();
            let size = sprite.custom_size.unwrap();
            assert!((1.0..=1.2).contains(&size.x) && size.x == size.y);
            assert_eq!(sprite.color, Color::WHITE);
            assert!((1.0..=2.0).contains(&drop.max_life), "{}", drop.max_life);
            // `CreateSweatParticle`: 70 % of the bro's speed, +60 up, and a
            // random part of 60 and 30 px/s; 400 px/s2 pull it down.
            assert!((10.0..=130.0).contains(&drop.vel.x), "{}", drop.vel);
            let fall = 400.0 / 60.0;
            assert!((30.0 - fall..=90.0 - fall).contains(&drop.vel.y));
            let off = tf.translation.truncate() - feet;
            assert!(off.x.abs() <= 6.0 + 3.0 && (off.y - 10.0).abs() <= 4.0 + 2.0);
        }
    }

    #[test]
    fn stride_dust_is_blown_back_and_soon_stops() {
        let mut app = dust_app(run_dust(Vec2::ZERO, 1.0, false));
        for _ in 0..13 {
            app.update();
        }
        // `Puff.velocity` decays with 15/s: 60.5 px/s carries it about 4 px.
        let x = dust_sprite(&mut app).unwrap().1.x;
        assert!((-4.8..-3.5).contains(&x), "x={x}");
    }

    #[test]
    fn barrel_sparks_flame_and_ceiling_debris_spawn_and_decay() {
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(test_sprites());
        app.insert_resource(CameraShake::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                spawn_vfx,
                update_vfx,
            )
                .chain(),
        );
        {
            let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
            msgs.write(VfxEvent::Explosion {
                pos: Vec2::new(60.0, 60.0),
                radius: 56.0,
            });
            msgs.write(VfxEvent::FlamePuff {
                pos: Vec2::new(20.0, 20.0),
            });
            msgs.write(VfxEvent::BarrelSparks {
                pos: Vec2::new(40.0, 20.0),
            });
            msgs.write(VfxEvent::CeilingDebris {
                pos: Vec2::new(80.0, 90.0),
                stone: true,
            });
        }
        app.update();
        assert!(
            app.world_mut()
                .query::<&AnimatedVfx>()
                .iter(app.world())
                .count()
                >= 8
        );
        assert!(
            app.world_mut()
                .query::<&DebrisParticle>()
                .iter(app.world())
                .count()
                >= 10
        );
    }

    #[test]
    fn explosion_blood_and_alert_vfx_spawn_and_expire_cleanly() {
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(test_sprites());
        app.insert_resource(CameraShake::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                spawn_vfx,
                update_vfx,
            )
                .chain(),
        );
        {
            let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
            msgs.write(VfxEvent::Explosion {
                pos: Vec2::new(100.0, 100.0),
                radius: 48.0,
            });
            msgs.write(VfxEvent::BloodBurst {
                pos: Vec2::new(120.0, 100.0),
                count: 6,
                big: false,
            });
            msgs.write(VfxEvent::AlertBubble {
                pos: Vec2::new(140.0, 128.0),
            });
            msgs.write(VfxEvent::MuzzleFlash {
                pos: Vec2::new(80.0, 100.0),
                facing: 1.0,
            });
        }
        app.update();
        let anim_count = app
            .world_mut()
            .query::<&AnimatedVfx>()
            .iter(app.world())
            .count();
        let debris_count = app
            .world_mut()
            .query::<&DebrisParticle>()
            .iter(app.world())
            .count();
        assert!(
            anim_count >= 10,
            "spawned fireballs, smoke, blood, alert, flash ({anim_count})"
        );
        assert!(
            debris_count >= 15,
            "spawned shrapnel, blood drops, gibs ({debris_count})"
        );
        assert!(app.world().resource::<CameraShake>().trauma > 0.5);

        // Advance 2.5 s so every animated VFX and particle finishes and despawns.
        for _ in 0..160 {
            app.update();
        }
        assert_eq!(
            app.world_mut()
                .query::<&AnimatedVfx>()
                .iter(app.world())
                .count(),
            0
        );
        assert_eq!(
            app.world_mut()
                .query::<&DebrisParticle>()
                .iter(app.world())
                .count(),
            0
        );
    }

    #[test]
    fn gib_splat_and_blood_drop_spawn_flesh_and_blood_particles() {
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(test_sprites());
        app.insert_resource(CameraShake::default());
        app.add_systems(Update, spawn_vfx);
        {
            let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
            msgs.write(VfxEvent::GibSplat {
                pos: Vec2::new(64.0, 32.0),
                vel: Vec2::new(40.0, -380.0),
            });
            msgs.write(VfxEvent::BloodDrop {
                pos: Vec2::new(64.0, 56.0),
                vel: Vec2::new(10.0, -100.0),
            });
            msgs.write(VfxEvent::BloodBurst {
                pos: Vec2::new(64.0, 32.0),
                count: 0,
                big: false,
            });
        }
        app.update();
        let mut sheets = app
            .world_mut()
            .query_filtered::<&Sprite, With<AnimatedVfx>>();
        let tints: Vec<_> = sheets.iter(app.world()).map(|s| s.color).collect();
        assert_eq!(tints, [RED, RED], "the gray blood sheet is tinted");
        assert_eq!(
            app.world_mut()
                .query::<&DebrisParticle>()
                .iter(app.world())
                .count(),
            31,
            "GibSplat (8 flesh gibs + 18 blood drops) + 1 BloodDrop + 4 gibs of BloodBurst"
        );
    }

    #[test]
    fn noisy_cricket_vfx_spawns_cyan_beam_plasma_ball_and_blue_sparks() {
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(test_sprites());
        app.insert_resource(CameraShake::default());
        app.insert_resource(DistortionWaves::default());
        app.add_systems(Update, spawn_vfx);
        {
            let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
            msgs.write(VfxEvent::NoisyMuzzleKick {
                pos: Vec2::new(60.0, 40.0),
                facing: 1.0,
            });
            msgs.write(VfxEvent::NoisyBeamSegment {
                pos: Vec2::new(76.0, 40.0),
                frame_time: 0.025,
            });
            msgs.write(VfxEvent::NoisyExplosion {
                pos: Vec2::new(140.0, 40.0),
                radius: 28.0,
            });
        }
        app.update();
        let anims = app
            .world_mut()
            .query::<&AnimatedVfx>()
            .iter(app.world())
            .count();
        let sparks = app
            .world_mut()
            .query::<&DebrisParticle>()
            .iter(app.world())
            .count();
        assert!(
            anims >= 13,
            "muzzle pop + beam segment + ball + wobble + 6 blue flames + 3 smoke ({anims})"
        );
        assert_eq!(
            sparks, 21,
            "5 muzzle sparks + 2 beam sparks + 14 explosion blue sparks = 21"
        );
        assert!(app.world().resource::<CameraShake>().trauma > 1.0);
        let dw = &app.world().resource::<DistortionWaves>().waves;
        assert_eq!(dw.len(), 1, "NoisyExplosion spawns Quick Distortion Wobble");
        assert!((dw[0].size - 52.0).abs() < 0.01);
        assert!((dw[0].grow_rate - 680.0).abs() < 0.01);
    }

    #[test]
    fn distortion_wave_expands_projects_to_uv_and_fades_out() {
        use std::time::Duration;
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        let mut waves = DistortionWaves::default();
        waves.spawn_noisy_wobble(Vec2::new(100.0, 50.0));
        app.insert_resource(waves);
        app.add_systems(Update, update_distortion_waves);
        let cam = app
            .world_mut()
            .spawn((
                Camera::default(),
                ParallaxCamera,
                Transform::from_xyz(100.0, 50.0, 0.0),
                DistortionUniform::default(),
            ))
            .id();

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(0.05));
        app.update();
        let u = app.world().get::<DistortionUniform>(cam).unwrap();
        assert!((u.waves[0].x - 0.5).abs() < 0.01, "centered u");
        assert!((u.waves[0].y - 0.5).abs() < 0.01, "centered v");
        assert!(u.waves[0].z > 0.12, "radius expanded ({})", u.waves[0].z);
        assert!(
            u.waves[0].w > 0.06,
            "lingering full-strength warp active ({})",
            u.waves[0].w
        );

        // Still clearly visible past 0.35s (authentic half-speed lingering feel!).
        for _ in 0..6 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(0.05));
            app.update();
        }
        assert!(
            app.world().get::<DistortionUniform>(cam).unwrap().waves[0].w > 0.025,
            "Quick Distortion Wobble remains clearly visible past 0.35s"
        );

        // A cutscene covers the level: its picture must not be warped, and the
        // wave goes on afterwards.
        let strength = |app: &App| app.world().get::<DistortionUniform>(cam).unwrap().waves[0].w;
        app.insert_resource(CutsceneState {
            active: true,
            ..default()
        });
        app.update();
        assert_eq!(strength(&app), 0.0);
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        app.update();
        assert!(strength(&app) > 0.0);

        // After ~0.95s total the wave finishes and clears the uniform slot cleanly.
        for _ in 0..14 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(0.05));
            app.update();
        }
        let u_end = app.world().get::<DistortionUniform>(cam).unwrap();
        assert_eq!(u_end.waves[0].w, 0.0);
        assert!(app.world().resource::<DistortionWaves>().waves.is_empty());
    }

    #[test]
    fn blast_shakes_jungle_foliage_around_trunk_root() {
        use std::time::Duration;
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, update_swaying_foliage);
        let tree = app
            .world_mut()
            .spawn((
                Transform::from_xyz(120.0, 64.0, -50.0),
                SwayingFoliage::new(Vec2::new(120.0, 64.0), Vec2::new(120.0, 16.0), -50.0),
            ))
            .id();
        app.world_mut()
            .resource_mut::<Messages<VfxEvent>>()
            .write(VfxEvent::Explosion {
                pos: Vec2::new(96.0, 24.0),
                radius: 48.0,
            });
        for _ in 0..6 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        let sway = app.world().get::<SwayingFoliage>(tree).unwrap();
        let tf = app.world().get::<Transform>(tree).unwrap();
        assert!(
            sway.angle < -0.05,
            "blast to the left bends tree crown to the right (angle={})",
            sway.angle
        );
        assert!(
            tf.translation.x > 120.5,
            "rotating around trunk root shifts crown x right (x={})",
            tf.translation.x
        );
    }

    #[test]
    fn bullets_and_blasts_shed_leaves_from_tree_canopy_up_to_leaf_budget() {
        use std::time::Duration;
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(test_sprites());
        app.add_systems(Update, update_swaying_foliage);

        let tree = app
            .world_mut()
            .spawn((
                Transform::from_xyz(120.0, 64.0, -50.0),
                SwayingFoliage::with_canopy(
                    Vec2::new(120.0, 64.0),
                    Vec2::new(120.0, 16.0),
                    -50.0,
                    Vec2::new(120.0, 74.0),
                    30,
                    BiomeTheme::Jungle,
                ),
            ))
            .id();
        // Hell trees have 0 leaves and never shed leaves.
        let hell_tree = app
            .world_mut()
            .spawn((
                Transform::from_xyz(120.0, 64.0, -50.0),
                SwayingFoliage::with_canopy(
                    Vec2::new(120.0, 64.0),
                    Vec2::new(120.0, 16.0),
                    -50.0,
                    Vec2::new(120.0, 74.0),
                    0,
                    BiomeTheme::Hell,
                ),
            ))
            .id();

        // Fire a bullet through the canopy across several cooldown windows.
        let bullet = app
            .world_mut()
            .spawn((
                Transform::from_xyz(120.0, 74.0, 0.0),
                Bullet {
                    vel: Vec2::new(400.0, 0.0),
                    life: 1.0,
                    anim_time: 0.0,
                    def: crate::assets::bro_defs::BROS[0].projectile,
                    pierce_left: 0,
                    hit_cooldown: 0.0,
                },
            ))
            .id();
        for _ in 0..12 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(0.7));
            app.update();
        }
        app.world_mut().despawn(bullet);

        let leaves_from_bullets = app.world_mut().query::<&Leaf>().iter(app.world()).count();
        assert!(
            leaves_from_bullets > 0,
            "bullets passing through tree canopy must shake it and shed leaves"
        );
        let sway = app.world().get::<SwayingFoliage>(tree).unwrap();
        assert!(
            sway.total_leaves < 30,
            "shedding leaves consumes tree total_leaves budget (left={})",
            sway.total_leaves
        );
        assert_eq!(
            app.world()
                .get::<SwayingFoliage>(hell_tree)
                .unwrap()
                .total_leaves,
            0
        );

        // Nearby explosion also sheds leaves from remaining budget.
        let before = leaves_from_bullets;
        app.world_mut()
            .resource_mut::<Messages<VfxEvent>>()
            .write(VfxEvent::Explosion {
                pos: Vec2::new(108.0, 20.0),
                radius: 48.0,
            });
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
        let after = app.world_mut().query::<&Leaf>().iter(app.world()).count();
        assert!(
            after > before,
            "explosion near tree must shed additional leaves ({before} -> {after})"
        );
    }

    #[test]
    fn explosion_and_block_collapse_emit_original_particle_density_and_plumes() {
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(test_sprites());
        app.insert_resource(CameraShake::default());
        app.add_systems(Update, (spawn_vfx, update_vfx).chain());

        {
            let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
            msgs.write(VfxEvent::Explosion {
                pos: Vec2::new(100.0, 100.0),
                radius: 48.0,
            });
            msgs.write(VfxEvent::BlockDestroyed {
                pos: Vec2::new(116.0, 100.0),
                kind: BlockDebrisKind::Dirt,
                blast_origin: Vec2::new(100.0, 100.0),
            });
            msgs.write(VfxEvent::BlockDestroyed {
                pos: Vec2::new(132.0, 100.0),
                kind: BlockDebrisKind::Wood,
                blast_origin: Vec2::new(100.0, 100.0),
            });
            msgs.write(VfxEvent::CeilingDebris {
                pos: Vec2::new(116.0, 116.0),
                stone: false,
            });
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();

        // 55 sparks + 3 plumes + 14 chunks + 25 dirt + 24 wood + 20 ceiling = 141 debris!
        let debris_count = app
            .world_mut()
            .query::<&DebrisParticle>()
            .iter(app.world())
            .count();
        assert!(
            debris_count >= 135,
            "explosion + per-tile destruction + ceiling crumble should emit >= 135 particles, got {debris_count}"
        );
        let plume_count = app
            .world_mut()
            .query::<&PlumeTrail>()
            .iter(app.world())
            .count();
        assert_eq!(
            plume_count, 3,
            "large explosion launches 3 smoke-plume trails"
        );

        // Advance two frames -> PlumeTrail emits 4x4 GridSheet PlumePuffAnim puffs!
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(0.03));
        app.update();
        let grid_puffs = app
            .world_mut()
            .query::<&GridSheet>()
            .iter(app.world())
            .count();
        assert!(
            grid_puffs >= 3,
            "arcing plumes should trail 4x4 PlumePuffAnim clouds, got {grid_puffs}"
        );
    }

    #[test]
    fn the_flame_of_a_soul_burns_behind_it_and_rises_slowly() {
        let mut app = App::new();
        app.add_message::<VfxEvent>();
        app.insert_resource(test_sprites());
        app.add_systems(Update, spawn_vfx);
        let pos = Vec2::new(40.0, 50.0);
        app.world_mut()
            .resource_mut::<Messages<VfxEvent>>()
            .write(VfxEvent::BackFlame { pos });
        app.update();

        let mut flames = app.world_mut().query::<(&Transform, &AnimatedVfx)>();
        let (tf, flame) = flames.single(app.world()).expect("one flame");
        assert_eq!(tf.translation.truncate(), pos);
        assert!(tf.translation.z < crate::doodads::Z_ENEMY - 0.3);
        assert!(tf.translation.z > crate::doodads::Z_DOODAD + 1.0);
        let life = flame.frame_time * flame.frames as f32;
        assert!((0.5..=0.7).contains(&life), "life {life}");
        // An acceleration of 35 px/s² from rest.
        let rise = flame.vel.y * life;
        assert!((4.0..=9.0).contains(&rise), "rise {rise}");
    }

    /// `level_megasatan` has blocks of the aliens, too.
    #[test]
    fn spores_drift_only_among_aliens() {
        use crate::level::{LevelData, LevelMeta};
        for (theme, cell, drifts) in [(0, 26, true), (4, 26, false), (4, 1, false), (2, 1, false)] {
            let mut app = App::new();
            let level = LevelData {
                width: 1,
                height: 1,
                spawn_tile: (0, 0),
                meta: LevelMeta { theme, ..default() },
                fg_lines: vec![],
                bg_lines: vec![],
                raw_terrain: vec![vec![cell]],
                raw_back: vec![vec![0]],
                doodads: vec![],
                triggers: vec![],
                ..default()
            };
            app.init_resource::<Time>()
                .insert_resource(level)
                .insert_resource(VfxSprites::default())
                .add_systems(Update, update_biome_ambience);
            app.world_mut()
                .spawn((ParallaxCamera, Transform::default()));
            app.update();
            let mut motes = app.world_mut().query::<&AnimatedVfx>();
            let count = motes.iter(app.world()).count();
            assert_eq!(count > 0, drifts, "theme {theme}, cell {cell}");
        }
    }
}
