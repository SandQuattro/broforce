//! Mission fail screen and level restart flow.
//!
//! Original flow: last life lost -> hero stays dead for the 1.8 s
//! `HeroController.broRespawnDelay` -> `LevelFinish(3)` -> black "MISSION
//! FAILED" screen -> `RestartLevel` reloads the scene, resets lives to 1 and
//! runs the `HeroTransport` intro/countdown again with the next bro.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::{
    HudSprites, L1Background, L1TerrainSprites, PlayerSprites, local_assets_dir, read_rgba_file,
    rgba_to_image,
};
use crate::audio::{HeliLoopAudio, MusicPlayer, MusicState, MusicTrack, Sfx, emit_sfx};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionSprites, ExtractionState};
use crate::hud::spawn_hud;
use crate::intro::{GoClips, spawn_intro_for_level};
use crate::level::{CampaignState, LevelData, load_mission_level};
use crate::parallax::{ParallaxCamera, ParallaxXOffset, spawn_background};
use crate::player::{ActiveBroDef, BroUnlocks, PendingBroSwitch, PlayerLives, spawn_player};
use crate::vfx::{CameraShake, VfxEvent};

use crate::terrain::{TerrainGrid, TerrainHealth, spawn_terrain};

const FAIL_SCREEN_TIME: f32 = 1.2;
const FAIL_TEXT_WIDTH: f32 = 156.0;

#[derive(Resource, Default)]
pub struct MissionFail {
    pub active: bool,
    pub timer: f32,
    pub overlay_spawned: bool,
    pub restart: bool,
}

#[derive(Component)]
pub struct FailOverlay;

#[derive(Resource, Default)]
pub struct ScreenFlash {
    pub timer: f32,
}

#[derive(Component)]
pub struct FlashOverlay;

pub fn update_screen_flash(
    time: Res<Time>,
    mut commands: Commands,
    mut flash: ResMut<ScreenFlash>,
    mut images: ResMut<Assets<Image>>,
    hud: Option<Res<HudSprites>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    overlays: Query<Entity, With<FlashOverlay>>,
) {
    if flash.timer > 0.0 {
        flash.timer = (flash.timer - time.delta_secs()).max(0.0);
    }
    if flash.timer > 0.0 {
        if overlays.is_empty()
            && let Ok(cam) = cam_q.single()
        {
            let white = hud.map(|h| h.white.clone()).unwrap_or_else(|| {
                images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false))
            });
            commands.entity(cam).with_children(|p| {
                p.spawn((
                    Sprite {
                        image: white,
                        color: Color::srgba(1.0, 1.0, 1.0, 0.85),
                        custom_size: Some(Vec2::new(800.0, 600.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 560.0),
                    FlashOverlay,
                ));
            });
        }
    } else {
        for e in &overlays {
            commands.entity(e).try_despawn();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_mission_fail(
    time: Res<Time>,
    mut commands: Commands,
    mut fail: ResMut<MissionFail>,
    mut images: ResMut<Assets<Image>>,
    hud: Option<Res<HudSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut fail_count: Local<u32>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
) {
    if !fail.active {
        return;
    }
    fail.timer += time.delta_secs();
    if !fail.overlay_spawned {
        let Ok(cam) = cam_q.single() else {
            return;
        };
        let root = local_assets_dir();
        let text = read_rgba_file(&root.join("props/mission_failed.rgba"))
            .ok()
            .map(|(w, h, px)| (images.add(rgba_to_image(w, h, px, false)), w, h));
        let white = hud
            .map(|h| h.white.clone())
            .unwrap_or_else(|| images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false)));
        commands.entity(cam).with_children(|p| {
            p.spawn((
                Sprite {
                    image: white,
                    color: Color::BLACK,
                    custom_size: Some(Vec2::new(800.0, 600.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 600.0),
                FailOverlay,
            ));
            if let Some((handle, w, h)) = text {
                let height = FAIL_TEXT_WIDTH * h as f32 / w as f32;
                p.spawn((
                    Sprite {
                        image: handle,
                        custom_size: Some(Vec2::new(FAIL_TEXT_WIDTH, height)),
                        ..default()
                    },
                    Transform::from_xyz(2.0, 7.0, 601.0),
                    FailOverlay,
                ));
            }
        });
        *fail_count += 1;
        emit_sfx(
            &mut sfx,
            if *fail_count >= 3 {
                Sfx::AnnouncerMissionFailedDesperate
            } else {
                Sfx::AnnouncerMissionFailed
            },
        );
        fail.overlay_spawned = true;
    }
    if fail.timer >= FAIL_SCREEN_TIME {
        fail.restart = true;
    }
}

#[derive(SystemParam)]
pub struct RestartAssets<'w> {
    pub asset_server: Res<'w, AssetServer>,
    pub campaign: Res<'w, CampaignState>,
    pub level: ResMut<'w, LevelData>,
    pub triggers: ResMut<'w, crate::triggers::TriggerRuntime>,
    pub grid: ResMut<'w, TerrainGrid>,
    pub terrain_hp: ResMut<'w, TerrainHealth>,
    pub bridges: ResMut<'w, crate::terrain::PendingBridgeCollapse>,
    pub collapses: ResMut<'w, crate::terrain::PendingBlockCollapse>,
    pub buffs: ResMut<'w, crate::player::ActiveSpecialBuffs>,
    pub hitstop: ResMut<'w, crate::vfx::HitStop>,
    pub bg: ResMut<'w, L1Background>,
    pub terrain_art: Res<'w, L1TerrainSprites>,
    pub sprites: ResMut<'w, PlayerSprites>,
    pub hud_sprites: ResMut<'w, HudSprites>,
    pub doodads_assets: Res<'w, DoodadSprites>,
    pub interactive_sprites: Option<Res<'w, crate::bosses::InteractiveSprites>>,
    pub final_boss_sprites: Option<Res<'w, crate::final_bosses::FinalBossSprites>>,
    pub extraction_sprites: Option<Res<'w, ExtractionSprites>>,
    pub images: ResMut<'w, Assets<Image>>,
}

#[derive(SystemParam)]
pub struct RestartState<'w> {
    pub fail: ResMut<'w, MissionFail>,
    pub active: ResMut<'w, ActiveBroDef>,
    pub unlocks: Option<ResMut<'w, BroUnlocks>>,
    pub settings: Option<Res<'w, crate::save::GameSettings>>,
    pub lives: ResMut<'w, PlayerLives>,
    pub pending: ResMut<'w, PendingBroSwitch>,
    pub cutscene_queue: ResMut<'w, CutsceneQueue>,
    pub cutscene_state: ResMut<'w, CutsceneState>,
    pub parallax: ResMut<'w, ParallaxXOffset>,
    pub screen_flash: ResMut<'w, ScreenFlash>,
    pub dirty: ResMut<'w, crate::terrain::TerrainDirty>,
    pub extraction: ResMut<'w, ExtractionState>,
    pub zipline: Option<ResMut<'w, crate::enemies::ZiplineRide>>,
    pub piloted_mech: Option<ResMut<'w, crate::bosses::PilotedMech>>,
    pub music: ResMut<'w, MusicState>,
    pub shake: ResMut<'w, CameraShake>,
    pub time_slow: ResMut<'w, crate::player::TimeSlow>,
    pub stats: ResMut<'w, crate::menu::MissionStats>,
    pub menu: ResMut<'w, crate::menu::MenuState>,
    pub distortion: ResMut<'w, crate::vfx::DistortionWaves>,
    pub explosions: ResMut<'w, Messages<crate::player::Explosion>>,
    pub enemy_explosions: Option<ResMut<'w, Messages<crate::player::EnemyExplosion>>>,
    pub barrel_push: Option<ResMut<'w, crate::terrain::BarrelPushState>>,
    pub stuns: ResMut<'w, Messages<crate::player::FlashStun>>,
    pub panics: ResMut<'w, Messages<crate::player::PanicPulse>>,
    pub sfx: ResMut<'w, Messages<Sfx>>,
    pub vfx: ResMut<'w, Messages<VfxEvent>>,
}

/// Rebuilds all non-camera entities and restarts the level with the next bro
/// and a fresh life counter (`GameModeController.RestartLevel`).
#[allow(clippy::type_complexity)]
pub fn restart_level(
    mut commands: Commands,
    mut assets: RestartAssets,
    mut state: RestartState,
    mut cam_q: Query<(Entity, &mut Transform), With<ParallaxCamera>>,
    entities: Query<Entity, (With<Transform>, Without<ParallaxCamera>)>,
    audio_entities: Query<Entity, Or<(With<MusicPlayer>, With<HeliLoopAudio>)>>,
) {
    if !state.fail.restart {
        return;
    }
    state.fail.active = false;
    state.fail.timer = 0.0;
    state.fail.overlay_spawned = false;
    state.fail.restart = false;
    state.extraction.reset();
    if let Some(z) = state.zipline.as_deref_mut() {
        *z = crate::enemies::ZiplineRide::default();
    }
    if let Some(pm) = state.piloted_mech.as_deref_mut() {
        *pm = crate::bosses::PilotedMech::default();
    }
    state.music.current = MusicTrack::None;
    state.music.heli_playing = false;
    *state.shake = CameraShake::default();
    state.time_slow.timer = 0.0;
    state.stats.reset();
    state.menu.spawned_for = None;
    state.distortion.waves.clear();
    state.explosions.clear();
    if let Some(eb) = state.enemy_explosions.as_deref_mut() {
        eb.clear();
    }
    if let Some(bp) = state.barrel_push.as_deref_mut() {
        *bp = crate::terrain::BarrelPushState::default();
    }
    state.stuns.clear();
    state.panics.clear();
    state.sfx.clear();
    state.vfx.clear();
    for e in &entities {
        commands.entity(e).try_despawn();
    }
    for e in &audio_entities {
        commands.entity(e).try_despawn();
    }
    let Ok((cam_e, mut cam_tf)) = cam_q.single_mut() else {
        return;
    };
    let root = local_assets_dir();
    *assets.level = load_mission_level(&root, assets.campaign.index);
    *assets.bg =
        L1Background::load_for_theme(&root, assets.level.biome_theme(), &mut assets.images);
    assets.triggers.reset(assets.level.triggers.len());
    let init_cam = assets.level.initial_camera();
    cam_tf.translation.x = init_cam.x;
    cam_tf.translation.y = init_cam.y;
    *state.parallax = ParallaxXOffset::default();
    state.screen_flash.timer = 0.0;
    *assets.grid = TerrainGrid::from_level(&assets.level);
    *assets.terrain_hp = TerrainHealth::from_grid(&assets.grid);
    assets.bridges.0.clear();
    assets.collapses.queue.clear();
    assets.buffs.clear_modes();
    assets.hitstop.timer = 0.0;
    state.dirty.0 = false;
    let ironbro = state
        .settings
        .as_deref()
        .is_some_and(|s| s.mode.is_ironbro());
    let next = if std::mem::take(&mut state.menu.keep_bro_on_restart) {
        if let Some(u) = state.unlocks.as_deref_mut() {
            u.ensure_unlocked(state.active.0.id);
        }
        state.active.0
    } else if let Some(u) = state.unlocks.as_deref_mut() {
        if ironbro && !u.has_alive_ironbro() {
            u.reset_ironbro();
        }
        u.select_next_bro_for_mode(state.active.0.id, false, ironbro)
            .0
    } else {
        state.active.0
    };
    state.active.0 = next;
    *assets.sprites = PlayerSprites::load(&root, &mut assets.images, &next);
    assets.hud_sprites.refresh(&root, &mut assets.images, &next);
    state.lives.0 = 1;
    state.pending.0 = None;
    state.pending.1 = false;
    state.cutscene_queue.0 = None;
    state.cutscene_state.active = false;
    state.cutscene_state.timer = 0.0;
    spawn_hud(
        &mut commands,
        cam_e,
        &assets.hud_sprites,
        next.special_ammo as usize,
    );
    spawn_background(&mut commands, &assets.bg, &assets.level.doodads, init_cam);
    spawn_terrain(
        &mut commands,
        &assets.terrain_art,
        &assets.grid,
        &assets.level,
    );
    spawn_intro_for_level(
        &mut commands,
        &assets.terrain_art,
        assets.extraction_sprites.as_deref(),
        &mut assets.images,
        GoClips::new(&assets.asset_server),
        &assets.grid,
        assets.level.meta.spawn_mode,
        assets.level.truck_start(),
    );
    spawn_player(&mut commands, &assets.sprites, &assets.level, &next);
    spawn_doodads(
        &mut commands,
        &assets.doodads_assets,
        &assets.terrain_art,
        &assets.grid,
        &assets.level,
    );
    spawn_world_hazards_and_bosses(
        &mut commands,
        &assets.doodads_assets,
        Some(&assets.terrain_art),
        assets.extraction_sprites.as_deref(),
        Some(&assets.hud_sprites),
        &assets.grid,
        &assets.level,
    );
    if let Some(inter) = assets.interactive_sprites.as_deref() {
        crate::bosses::spawn_interactive_and_bosses(
            &mut commands,
            inter,
            &assets.grid,
            &assets.level,
        );
    }
    if let Some(fb) = assets.final_boss_sprites.as_deref() {
        crate::final_bosses::spawn_final_bosses(
            &mut commands,
            fb,
            &assets.doodads_assets,
            assets.extraction_sprites.as_deref(),
            &assets.grid,
            &assets.level,
        );
    }
}
