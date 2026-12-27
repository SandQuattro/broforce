//! Mission fail screen and level restart flow.
//!
//! Original flow: last life lost -> hero stays dead for the 1.8 s
//! `HeroController.broRespawnDelay` -> `LevelFinish(3)` -> black "MISSION
//! FAILED" screen -> `RestartLevel` reloads the scene, resets lives to 1 and
//! runs the `HeroTransport` intro/countdown again with the next bro.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::ambience::{AmbientEffect, AmbientLoop};
use crate::assets::{
    HudSprites, L1Background, L1TerrainSprites, PlayerSprites, local_assets_dir, read_rgba_file,
    rgba_to_image,
};
use crate::audio::{HeliLoopAudio, MusicPlayer, MusicState, Sfx, emit_sfx};
use crate::brotality::Brotality;
use crate::countdown::Countdown;
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionSprites, ExtractionState};
use crate::hud::spawn_hud;
use crate::intro::spawn_intro_for_level;
use crate::level::{CampaignState, LevelData, RestartPoint, load_mission_level};
use crate::parallax::{ParallaxCamera, ParallaxXOffset, spawn_background};
use crate::player::{ActiveBroDef, BroUnlocks, PendingBroSwitch, PlayerLives, spawn_player};
use crate::vfx::{CameraShake, VfxEvent, next_unit};
use crate::weather::Weather;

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

/// `GameModeController.campaignLevelFailCount`.
#[derive(Resource, Default)]
pub struct LevelFails {
    mission: usize,
    count: u32,
}

impl LevelFails {
    pub fn add(&mut self, mission: usize) {
        *self = Self {
            mission,
            count: self.of(mission) + 1,
        };
    }

    pub fn of(&self, mission: usize) -> u32 {
        if self.mission == mission {
            self.count
        } else {
            0
        }
    }
}

/// `Announcer.AnnounceFailure`, which often has nothing to say any more.
fn fail_phrase(fails: u32, rng: &mut u32) -> Option<Sfx> {
    if fails != 3 && (fails <= 5 || next_unit(rng) <= 0.3) {
        return Some(Sfx::AnnouncerMissionFailed);
    }
    (fails <= 5 || next_unit(rng) < 0.2).then_some(Sfx::AnnouncerMissionFailedDesperate)
}

#[derive(Component)]
pub struct FailOverlay;

#[allow(clippy::too_many_arguments)]
pub fn update_mission_fail(
    time: Res<Time>,
    mut commands: Commands,
    mut fail: ResMut<MissionFail>,
    mut images: ResMut<Assets<Image>>,
    hud: Option<Res<HudSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    campaign: Res<CampaignState>,
    mut fails: ResMut<LevelFails>,
    mut rng: Local<u32>,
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
        fails.add(campaign.index);
        if let Some(phrase) = fail_phrase(fails.of(campaign.index), &mut rng) {
            emit_sfx(&mut sfx, phrase);
        }
        fail.overlay_spawned = true;
    }
    if fail.timer >= FAIL_SCREEN_TIME {
        fail.restart = true;
    }
}

#[derive(SystemParam)]
pub struct RestartAssets<'w> {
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
    pub weather: ResMut<'w, Weather>,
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
    pub fails: ResMut<'w, LevelFails>,
    pub countdown: ResMut<'w, Countdown>,
    pub restart_point: ResMut<'w, RestartPoint>,
    pub brotality: ResMut<'w, Brotality>,
    pub active: ResMut<'w, ActiveBroDef>,
    pub unlocks: Option<ResMut<'w, BroUnlocks>>,
    pub settings: Option<Res<'w, crate::save::GameSettings>>,
    pub lives: ResMut<'w, PlayerLives>,
    pub pending: ResMut<'w, PendingBroSwitch>,
    pub cutscene_queue: ResMut<'w, CutsceneQueue>,
    pub cutscene_state: ResMut<'w, CutsceneState>,
    pub parallax: ResMut<'w, ParallaxXOffset>,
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
    pub cues: ResMut<'w, Messages<crate::triggers::LevelCue>>,
}

/// Rebuilds all non-camera entities and restarts the level with the next bro
/// and a fresh life counter (`GameModeController.RestartLevel`).
#[allow(clippy::type_complexity)]
pub fn restart_level(
    mut commands: Commands,
    mut assets: RestartAssets,
    mut state: RestartState,
    mut cam_q: Query<(Entity, &mut Transform), With<ParallaxCamera>>,
    entities: Query<Entity, (With<Transform>, Without<ParallaxCamera>, Without<Camera>)>,
    audio_entities: Query<
        Entity,
        Or<(
            With<MusicPlayer>,
            With<HeliLoopAudio>,
            With<AmbientLoop>,
            With<AmbientEffect>,
        )>,
    >,
) {
    if !state.fail.restart {
        return;
    }
    let died = std::mem::take(&mut state.fail.active);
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
    *state.music = MusicState::default();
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
    state.cues.clear();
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
    let mut level = load_mission_level(&root, assets.campaign.index);
    let again = died && level.triggers == assets.level.triggers;
    // `Map.ClearSuperCheckpointStatus`, and a new count of failures.
    if !died {
        state.restart_point.0 = None;
        *state.fails = LevelFails::default();
    }
    state.countdown.restart();
    if let Some(tower) = state.restart_point.0 {
        level.start_from(tower);
    }
    state.brotality.restart(state.restart_point.0.is_some());
    assets.triggers.reset(&level.triggers, again);
    *assets.level = level;
    *assets.bg = L1Background::load_for_level(&root, &assets.level, &mut assets.images);
    *assets.weather = Weather::new(assets.level.biome_theme(), &assets.level.meta);
    let init_cam = assets.level.initial_camera();
    cam_tf.translation.x = init_cam.x;
    cam_tf.translation.y = init_cam.y;
    *state.parallax = ParallaxXOffset::default();
    *assets.grid = TerrainGrid::load(&assets.level);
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
    spawn_background(&mut commands, &assets.bg, &assets.level, init_cam);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_belong_to_their_mission() {
        let mut fails = LevelFails::default();
        fails.add(1);
        fails.add(1);
        assert_eq!((fails.of(1), fails.of(2)), (2, 0));
        fails.add(2);
        assert_eq!((fails.of(1), fails.of(2)), (0, 1));
    }

    #[test]
    fn the_phrase_after_a_failure_depends_on_their_number() {
        let calm = Some(Sfx::AnnouncerMissionFailed);
        let worried = Some(Sfx::AnnouncerMissionFailedDesperate);
        let mut rng = 0;
        for (fails, phrase) in [(1, calm), (2, calm), (3, worried), (4, calm), (5, calm)] {
            assert!((0..50).all(|_| fail_phrase(fails, &mut rng) == phrase));
        }
        let later: Vec<_> = (0..200).map(|_| fail_phrase(6, &mut rng)).collect();
        let share = |wanted| later.iter().filter(|phrase| **phrase == wanted).count();
        assert!((40..80).contains(&share(calm)), "{}", share(calm));
        assert!((90..135).contains(&share(None)), "{}", share(None));
    }
}
