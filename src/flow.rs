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
use crate::coop::{
    CoopArt, CoopPendingSwitches, CoopReviveQueue, CoopRoster, MAX_LOCAL_PLAYERS, PlayerSlot,
    initial_bro_for_slot,
};
use crate::countdown::Countdown;
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionSprites, ExtractionState};
use crate::hud::{spawn_hud, spawn_player_hud};
use crate::intro::spawn_intro_for_level;
use crate::level::{
    BiomeTheme, CampaignKind, CampaignState, LevelData, LevelMeta, RestartPoint,
    load_brodown_arena, load_campaign_level, load_race_course, load_versus_arena,
};
use crate::parallax::{ParallaxCamera, ParallaxXOffset, spawn_background};
use crate::player::{
    ActiveBroDef, BroUnlocks, PendingBroSwitch, PlayerLives, spawn_player, spawn_player_for_slot,
    starting_ammo,
};
use crate::vfx::{CameraShake, DistortionWaves, VfxEvent, next_unit};
use crate::weather::Weather;

use crate::terrain::{TerrainGrid, TerrainHealth, spawn_terrain};

const FAIL_SCREEN_TIME: f32 = 1.2;
const FAIL_TEXT_WIDTH: f32 = 156.0;
/// The time that a slow frame counts for on the screens between the levels.
pub const LONGEST_STEP: f32 = 0.03334;

#[derive(Resource, Default)]
pub struct MissionFail {
    pub active: bool,
    pub timer: f32,
    pub overlay_spawned: bool,
    pub restart: bool,
    /// Monotonic counter incremented on every `restart_level` so online
    /// Clients detect same-level restarts (`SceneStartMsg.restart_gen`).
    pub restart_gen: u16,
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
    net: Option<Res<crate::net::NetSession>>,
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
    if fail.timer >= FAIL_SCREEN_TIME && !net.is_some_and(|n| n.is_client()) {
        fail.restart = true;
    }
}

/// Everything that one scene shows and plays.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Stage<'w, 's> {
    things: Query<'w, 's, Entity, (With<Transform>, Without<ParallaxCamera>, Without<Camera>)>,
    sounds: Query<
        'w,
        's,
        Entity,
        Or<(
            With<MusicPlayer>,
            With<HeliLoopAudio>,
            With<AmbientLoop>,
            With<AmbientEffect>,
        )>,
    >,
}

impl Stage<'_, '_> {
    pub fn clear(&self, commands: &mut Commands) {
        for entity in self.things.iter().chain(&self.sounds) {
            commands.entity(entity).try_despawn();
        }
    }
}

/// What is left of a level when a scene that is no level takes its place.
#[derive(SystemParam)]
pub struct Remains<'w, 's> {
    fail: ResMut<'w, MissionFail>,
    extraction: ResMut<'w, ExtractionState>,
    music: ResMut<'w, MusicState>,
    weather: ResMut<'w, Weather>,
    wind: ResMut<'w, ParallaxXOffset>,
    waves: ResMut<'w, DistortionWaves>,
    stage: Stage<'w, 's>,
}

impl Remains<'_, '_> {
    pub fn clear(&mut self, commands: &mut Commands) {
        *self.fail = MissionFail::default();
        self.extraction.reset();
        *self.music = MusicState::default();
        // No colours, no glow, and no sounds of a place.
        *self.weather = Weather::new(BiomeTheme::Jungle, &LevelMeta::default());
        *self.wind = ParallaxXOffset::default();
        self.waves.waves.clear();
        self.stage.clear(commands);
    }
}

/// `Fader`: a new scene comes out of the black.
#[derive(Component)]
pub struct Reveal {
    black: f32,
}

impl Reveal {
    pub fn spawn(commands: &mut Commands, camera: Entity) {
        commands.spawn((
            Self { black: 1.0 },
            Sprite::from_color(Color::BLACK, Vec2::new(800.0, 600.0)),
            // Above the menus.
            Transform::from_xyz(0.0, 0.0, 720.0),
            ChildOf(camera),
        ));
    }
}

pub fn reveal(
    mut commands: Commands,
    time: Res<Time>,
    mut covers: Query<(Entity, &mut Reveal, &mut Sprite)>,
) {
    for (entity, mut cover, mut sprite) in &mut covers {
        cover.black -= 3.0 * time.delta_secs().min(LONGEST_STEP);
        sprite.color.set_alpha(cover.black.max(0.0));
        if cover.black <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

#[derive(SystemParam)]
pub struct RestartAssets<'w> {
    pub campaign: Res<'w, CampaignState>,
    pub campaign_kind: Option<Res<'w, CampaignKind>>,
    pub level: ResMut<'w, LevelData>,
    pub triggers: ResMut<'w, crate::triggers::TriggerRuntime>,
    pub grid: ResMut<'w, TerrainGrid>,
    pub terrain_hp: ResMut<'w, TerrainHealth>,
    pub buffs: ResMut<'w, crate::player::ActiveSpecialBuffs>,
    pub coop_buffs: Option<ResMut<'w, crate::player::CoopBuffs>>,
    pub bg: ResMut<'w, L1Background>,
    pub weather: ResMut<'w, Weather>,
    pub terrain_art: ResMut<'w, L1TerrainSprites>,
    pub sound_bank: Option<Res<'w, crate::audio::SoundBank>>,
    pub sprites: ResMut<'w, PlayerSprites>,
    pub hud_sprites: ResMut<'w, HudSprites>,
    pub doodads_assets: ResMut<'w, DoodadSprites>,
    pub interactive_sprites: Option<ResMut<'w, crate::bosses::InteractiveSprites>>,
    pub final_boss_sprites: Option<ResMut<'w, crate::final_bosses::FinalBossSprites>>,
    pub extraction_sprites: Option<ResMut<'w, ExtractionSprites>>,
    pub field_art: Option<Res<'w, crate::force_field::FieldArt>>,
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
    pub progress: Option<Res<'w, crate::save::CampaignProgress>>,
    pub journey: Option<Res<'w, crate::world_map::progress::Journey>>,
    pub lives: ResMut<'w, PlayerLives>,
    pub roster: Option<ResMut<'w, CoopRoster>>,
    pub coop_art: Option<ResMut<'w, CoopArt>>,
    pub coop_pending: Option<ResMut<'w, CoopPendingSwitches>>,
    pub revive_queue: Option<ResMut<'w, CoopReviveQueue>>,
    pub pending: ResMut<'w, PendingBroSwitch>,
    pub cutscene_queue: ResMut<'w, CutsceneQueue>,
    pub cutscene_state: ResMut<'w, CutsceneState>,
    pub parallax: ResMut<'w, ParallaxXOffset>,
    pub dirty: ResMut<'w, crate::terrain::TerrainDirty>,
    pub extraction: ResMut<'w, ExtractionState>,
    pub piloted_mech: Option<ResMut<'w, crate::bosses::PilotedMech>>,
    pub music: ResMut<'w, MusicState>,
    pub shake: ResMut<'w, CameraShake>,
    pub time_slow: ResMut<'w, crate::player::TimeSlow>,
    pub stats: ResMut<'w, crate::menu::MissionStats>,
    pub menu: ResMut<'w, crate::menu::MenuState>,
    pub versus: Option<ResMut<'w, crate::versus::VersusState>>,
    pub extra: Option<ResMut<'w, crate::extra_modes::ExtraModeState>>,
    pub editor: Option<ResMut<'w, crate::editor::EditorState>>,
    pub distortion: ResMut<'w, crate::vfx::DistortionWaves>,
    pub explosions: ResMut<'w, Messages<crate::player::Explosion>>,
    pub enemy_explosions: Option<ResMut<'w, Messages<crate::player::EnemyExplosion>>>,
    pub barrel_push: Option<ResMut<'w, crate::terrain::BarrelPushState>>,
    pub flashes: ResMut<'w, Messages<crate::doodads::BlindPulse>>,
    pub panics: ResMut<'w, Messages<crate::player::PanicPulse>>,
    pub sfx: ResMut<'w, Messages<Sfx>>,
    pub vfx: ResMut<'w, Messages<VfxEvent>>,
    pub cues: ResMut<'w, Messages<crate::triggers::LevelCue>>,
}

/// Rebuilds all non-camera entities and restarts the level with the next bro
/// and a fresh life counter (`GameModeController.RestartLevel`).
pub fn restart_level(
    mut commands: Commands,
    mut assets: RestartAssets,
    mut state: RestartState,
    mut net: Option<ResMut<crate::net::NetSession>>,
    mut cam_q: Query<(Entity, &mut Transform), With<ParallaxCamera>>,
    stage: Stage,
) {
    if !state.fail.restart {
        return;
    }
    let died = std::mem::take(&mut state.fail.active);
    state.fail.timer = 0.0;
    state.fail.overlay_spawned = false;
    state.fail.restart = false;
    state.fail.restart_gen = state.fail.restart_gen.wrapping_add(1);
    state.extraction.reset();
    if let Some(pm) = state.piloted_mech.as_deref_mut() {
        *pm = crate::bosses::PilotedMech::default();
    }
    *state.music = MusicState::default();
    *state.shake = CameraShake::default();
    state.time_slow.timer = 0.0;
    state.menu.spawned_for = None;
    state.distortion.waves.clear();
    state.explosions.clear();
    if let Some(eb) = state.enemy_explosions.as_deref_mut() {
        eb.clear();
    }
    if let Some(bp) = state.barrel_push.as_deref_mut() {
        *bp = crate::terrain::BarrelPushState::default();
    }
    state.flashes.clear();
    state.panics.clear();
    state.sfx.clear();
    state.vfx.clear();
    state.cues.clear();
    stage.clear(&mut commands);
    let Ok((cam_e, mut cam_tf)) = cam_q.single_mut() else {
        return;
    };
    Reveal::spawn(&mut commands, cam_e);
    let root = local_assets_dir();
    let versus_kind = state
        .versus
        .as_deref()
        .map_or(crate::versus::VersusKind::Off, |v| v.kind);
    let extra_kind = state
        .extra
        .as_deref()
        .map_or(crate::extra_modes::ExtraModeKind::Off, |e| e.kind);
    let is_versus = !matches!(versus_kind, crate::versus::VersusKind::Off);
    let uses_arena_spawns = state
        .versus
        .as_deref()
        .is_some_and(crate::versus::VersusState::uses_arena_spawns)
        || extra_kind == crate::extra_modes::ExtraModeKind::SuicideHorde;
    if let Some(ex) = state.extra.as_deref_mut()
        && ex.is_active()
    {
        if ex.is_explosion_run() {
            ex.total_attempts += 1;
            if died {
                ex.total_fails += 1;
                ex.wins_in_a_row = 0;
            }
        }
        ex.reset_level_runtime();
    }
    let mut level = if let Some(custom) = state
        .editor
        .as_deref()
        .and_then(crate::editor::EditorState::active_level)
    {
        custom
    } else {
        match versus_kind {
            crate::versus::VersusKind::Deathmatch => {
                let idx = state.versus.as_deref().map_or(0, |v| v.arena_index);
                load_versus_arena(&root, idx)
            }
            crate::versus::VersusKind::BroDown => load_brodown_arena(&root),
            crate::versus::VersusKind::Race => {
                let idx = state.versus.as_deref().map_or(0, |v| v.arena_index);
                load_race_course(&root, idx)
            }
            crate::versus::VersusKind::Off => match extra_kind {
                crate::extra_modes::ExtraModeKind::ExplosionRun => {
                    let idx = state.extra.as_deref().map_or(0, |e| e.course_index);
                    load_race_course(&root, idx)
                }
                crate::extra_modes::ExtraModeKind::SuicideHorde => {
                    let idx = state.extra.as_deref().map_or(0, |e| e.course_index);
                    load_versus_arena(&root, idx)
                }
                crate::extra_modes::ExtraModeKind::Off => {
                    let kind = assets
                        .campaign_kind
                        .as_deref()
                        .copied()
                        .unwrap_or(CampaignKind::WorldMap);
                    load_campaign_level(&root, kind, assets.campaign.index)
                }
            },
        }
    };
    let again = died && level.triggers == assets.level.triggers;
    // `Map.ClearSuperCheckpointStatus`, and a new count of failures.
    if let Some(ns) = net.as_deref_mut().filter(|n| n.is_client()) {
        // Authoritative super-checkpoint comes from Host's `SceneStart`.
        state.restart_point.0 = ns.pending_restart_point.map(|(c, r)| (c as i32, r as i32));
        if state.restart_point.0.is_none() {
            *state.fails = LevelFails::default();
        }
    } else if !died {
        state.restart_point.0 = None;
        *state.fails = LevelFails::default();
    }
    state.countdown.restart();
    if let Some(tower) = state.restart_point.0 {
        level.start_from(tower);
    }
    *state.stats = state.brotality.restart(state.restart_point.0.is_some());
    assets.triggers.reset(&level.triggers, again);
    *assets.level = level;
    *assets.bg = L1Background::load_for_level(&root, &assets.level, &mut assets.images);
    if !again {
        *assets.terrain_art =
            L1TerrainSprites::load_for_level(&root, &assets.level, &mut assets.images);
        if let Some(sb) = assets.sound_bank.as_deref() {
            sb.clear_bank_cache();
        }
    }
    *assets.weather = Weather::new(assets.level.biome_theme(), &assets.level.meta);
    let init_cam = assets.level.initial_camera();
    cam_tf.translation.x = init_cam.x;
    cam_tf.translation.y = init_cam.y;
    *state.parallax = ParallaxXOffset::default();
    let mode = state
        .settings
        .as_deref()
        .map_or_else(crate::save::GameMode::default, |s| s.mode);
    let in_campaign = state.journey.as_deref().is_some_and(|j| j.is_on);
    let level_seed = if let Some(ns) = net.as_deref_mut() {
        if ns.is_client() {
            ns.client_mooks.clear();
            ns.client_mooks_cleared_gen = 0;
            ns.client_actors_bound_gen = 0;
            ns.client_dynamic_bound_gen = 0;
            ns.pending_level_seed
                .unwrap_or_else(crate::terrain::generate_level_seed)
        } else {
            let s = crate::terrain::generate_level_seed();
            ns.current_level_seed = s;
            ns.current_restart_point = state
                .restart_point
                .0
                .map(|(c, r)| (c.max(0) as u16, r.max(0) as u16));
            ns.next_net_id = 1;
            ns.host_mook_ids.clear();
            ns.host_actor_ids.clear();
            ns.host_despawned_actor_ids.clear();
            ns.rolled_shadow.clear();
            ns.host_actors_bound_gen = 0;
            if ns.is_host() {
                ns.host_needs_initial_rle = true;
            }
            s
        }
    } else {
        crate::terrain::generate_level_seed()
    };
    *assets.grid = match state.progress.as_deref() {
        Some(progress) => TerrainGrid::load_for_campaign_with_seed(
            &assets.level,
            progress,
            mode,
            in_campaign,
            level_seed,
        ),
        None => TerrainGrid::load_with_seed(&assets.level, level_seed),
    };
    *assets.terrain_hp = TerrainHealth::from_grid(&assets.grid);
    if !again {
        *assets.doodads_assets =
            DoodadSprites::load_for_level(&root, &assets.level, &assets.grid, &mut assets.images);
        if let Some(inter) = assets.interactive_sprites.as_deref_mut() {
            *inter = crate::bosses::InteractiveSprites::load_for_level(
                &root,
                &assets.level,
                &assets.grid,
                &mut assets.images,
            );
        }
        if let Some(fb) = assets.final_boss_sprites.as_deref_mut() {
            *fb = crate::final_bosses::FinalBossSprites::load_for_level(
                &root,
                &assets.level,
                &mut assets.images,
            );
        }
        if let Some(ext) = assets.extraction_sprites.as_deref_mut() {
            ext.sync_from_doodads(&assets.doodads_assets);
        }
    }
    assets.buffs.clear_modes();
    assets.buffs.return_zones.clear();
    if let Some(cb) = assets.coop_buffs.as_deref_mut() {
        for slot in &mut cb.slots {
            slot.clear_modes();
            slot.return_zones.clear();
        }
    }
    state.dirty.0 = false;
    let ironbro = state
        .settings
        .as_deref()
        .is_some_and(|s| s.mode.is_ironbro());
    let forced: Vec<usize> = assets
        .level
        .meta
        .forced_bros()
        .iter()
        .filter_map(|&ht| crate::assets::hero_type_to_bro_id(ht as i32))
        .collect();
    let next = if is_versus {
        let pick_id = state.versus.as_deref().map_or(0, |v| v.selected_bros[0]);
        *crate::assets::bro_defs::by_id(pick_id).unwrap_or(&crate::assets::bro_defs::BROS[0])
    } else if !forced.is_empty() {
        let cur = state.active.0.id;
        let pick_id =
            if std::mem::take(&mut state.menu.keep_bro_on_restart) && forced.contains(&cur) {
                cur
            } else {
                let next_idx = forced
                    .iter()
                    .position(|&id| id == cur)
                    .map(|i| (i + 1) % forced.len())
                    .unwrap_or(0);
                forced[next_idx]
            };
        *crate::assets::bro_defs::by_id(pick_id).unwrap_or(&crate::assets::bro_defs::BROS[0])
    } else if std::mem::take(&mut state.menu.keep_bro_on_restart) {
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
    let start_lives = state
        .versus
        .as_deref()
        .filter(|v| v.is_active())
        .map_or(1, crate::versus::VersusState::starting_lives);
    let versus_participants = state
        .versus
        .as_deref()
        .filter(|v| v.is_active())
        .map(|v| v.participants);
    state.lives.0 = start_lives as u32;
    state.pending.0 = None;
    state.pending.1 = false;
    if let Some(cp) = state.coop_pending.as_deref_mut() {
        *cp = CoopPendingSwitches::default();
    }
    if let Some(rq) = state.revive_queue.as_deref_mut() {
        rq.pending.clear();
    }
    let joined_extra: Vec<(u8, Color)> = if let Some(r_mut) = state.roster.as_deref_mut() {
        r_mut.death_order.clear();
        let mut extras = Vec::new();
        for slot in 0..MAX_LOCAL_PLAYERS {
            let slot_u8 = slot as u8;
            let allowed = versus_participants.is_none_or(|p| p[slot]);
            if r_mut.is_joined(slot_u8) && allowed {
                r_mut.mark_alive(slot_u8);
                r_mut.set_lives(slot_u8, start_lives);
                if slot > 0 {
                    extras.push((slot_u8, r_mut.color(slot_u8)));
                }
            }
        }
        extras
    } else {
        Vec::new()
    };
    state.cutscene_queue.0 = None;
    state.cutscene_state.active = false;
    state.cutscene_state.timer = 0.0;
    let arena_spawns = assets.level.spawn_points();
    spawn_hud(
        &mut commands,
        cam_e,
        &assets.hud_sprites,
        starting_ammo(&next) as usize,
        start_lives as usize,
    );
    spawn_background(&mut commands, &assets.bg, &assets.level, init_cam);
    spawn_terrain(
        &mut commands,
        &assets.terrain_art,
        &assets.grid,
        &assets.level,
    );
    if !uses_arena_spawns {
        spawn_intro_for_level(
            &mut commands,
            &assets.terrain_art,
            assets.extraction_sprites.as_deref(),
            &assets.grid,
            &assets.level,
        );
        spawn_player(&mut commands, &assets.sprites, &assets.level, &next);
    } else if versus_participants.is_none_or(|p| p[0]) {
        spawn_player_for_slot(
            &mut commands,
            &assets.sprites,
            &assets.level,
            &next,
            PlayerSlot::P1,
            Some(arena_spawns[0]),
            false,
        );
    }
    for (slot_u8, color) in joined_extra {
        let def = if is_versus {
            let pick_id = state
                .versus
                .as_deref()
                .map_or(slot_u8 as usize, |v| v.selected_bros[slot_u8 as usize]);
            *crate::assets::bro_defs::by_id(pick_id).unwrap_or(&crate::assets::bro_defs::BROS[0])
        } else if let Some(u) = state.unlocks.as_deref_mut() {
            let avoid = state
                .coop_art
                .as_deref()
                .and_then(|a| a.def(slot_u8))
                .map_or(next.id, |d| d.id);
            u.select_next_bro_for_mode(avoid, false, ironbro).0
        } else {
            initial_bro_for_slot(slot_u8, next.id)
        };
        let slot_sprites = PlayerSprites::load_for_slot(&root, &mut assets.images, &def, slot_u8);
        let slot_hud = HudSprites::load(&root, &mut assets.images, &def);
        let spawn_override =
            uses_arena_spawns.then(|| arena_spawns[slot_u8 as usize % arena_spawns.len()]);
        spawn_player_for_slot(
            &mut commands,
            &slot_sprites,
            &assets.level,
            &def,
            PlayerSlot(slot_u8),
            spawn_override,
            !uses_arena_spawns,
        );
        spawn_player_hud(
            &mut commands,
            cam_e,
            &slot_hud,
            PlayerSlot(slot_u8),
            color,
            starting_ammo(&def) as usize,
            start_lives as usize,
        );
        if let Some(art) = state.coop_art.as_deref_mut() {
            art.set_slot(slot_u8, def, slot_sprites, slot_hud);
        }
    }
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
    let is_hard = state.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    crate::force_field::spawn_level_force_fields(
        &mut commands,
        assets.field_art.as_deref(),
        &assets.level,
        is_hard,
    );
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

    #[test]
    fn a_scene_comes_out_of_the_black_in_a_third_of_a_second() {
        let mut app = App::new();
        app.init_resource::<Time>().add_systems(Update, reveal);
        let camera = app.world_mut().spawn_empty().id();
        Reveal::spawn(&mut app.world_mut().commands(), camera);
        app.world_mut().flush();
        let mut step = |seconds: f32| {
            let step = std::time::Duration::from_secs_f32(seconds);
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
            let mut covers = app.world_mut().query_filtered::<&Sprite, With<Reveal>>();
            covers
                .iter(app.world())
                .next()
                .map(|cover| cover.color.alpha())
        };
        // The level has taken its time to load.
        let dark = step(2.0).unwrap();
        assert!((dark - 0.9).abs() < 0.01, "{dark}");
        for _ in 0..4 {
            step(0.033);
        }
        let half = step(0.033).unwrap();
        assert!((half - 0.4).abs() < 0.02, "{half}");
        for _ in 0..5 {
            step(0.033);
        }
        assert_eq!(step(0.033), None);
    }
}
