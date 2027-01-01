use bevy::{
    camera::{ImageRenderTarget, RenderTarget, ScalingMode},
    prelude::*,
    render::render_resource::{TextureFormat, TextureUsages},
};

use crate::ammo_box::SupplySprites;
use crate::assets::{
    self, HudSprites, L1Background, L1TerrainSprites, PlayerSprites, bro_defs, local_assets_dir,
};
use crate::audio::{MusicState, SoundBank};
use crate::bosses::{InteractiveSprites, spawn_interactive_and_bosses};
use crate::coop::{
    CoopArt, CoopRoster, PlayerSlot, initial_bro_for_slot, initial_input_slots,
    initial_player_count,
};
use crate::countdown::CountdownArt;
use crate::cutscene::{CutsceneQueue, CutsceneState, SeenIntros};
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::editor::EditorState;
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extra_modes::{ExtraModeKind, ExtraModeState};
use crate::extraction::{ExtractionSprites, ExtractionState};
use crate::final_bosses::{FinalBossSprites, spawn_final_bosses};
use crate::flow::MissionFail;
use crate::force_field::{FieldArt, spawn_level_force_fields};
use crate::hud::{spawn_hud, spawn_player_hud};
use crate::intro::spawn_intro_for_level;
use crate::layers::{Layer, spawn_other_cameras};
use crate::level::{
    CampaignKind, CampaignState, load_campaign_level, load_race_course, load_versus_arena,
};
use crate::menu::{MenuAssets, MenuState};
use crate::parallax::{ParallaxCamera, ParallaxXOffset, VIEW_HALF_WIDTH, spawn_background};
use crate::player::{
    self, ActiveBroDef, ActiveSpecialBuffs, CoopBuffs, PendingBroSwitch, PlayerLives, StrikeHits,
    TimeSlow, spawn_player, spawn_player_for_slot,
};
use crate::save::{CampaignProgress, GameSettings, load_initial_save};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth, spawn_terrain};
use crate::triggers::TriggerRuntime;
use crate::versus::VersusState;
use crate::vfx::{CameraShake, DistortionUniform, VfxSprites};
use crate::weather::Weather;

use super::debug::OffscreenShot;

#[allow(clippy::too_many_arguments)]
pub(super) fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
    campaign: Res<CampaignState>,
    campaign_kind: Res<CampaignKind>,
    mut versus: ResMut<VersusState>,
    extra: Res<ExtraModeState>,
    editor: Res<EditorState>,
    mut menu_state: ResMut<MenuState>,
    mut trigger_rt: ResMut<TriggerRuntime>,
    field_art: Option<Res<FieldArt>>,
) {
    let root = local_assets_dir();
    let is_versus = versus.is_active();
    let uses_arena_spawns = versus.uses_arena_spawns() || extra.is_suicide_horde();
    let level = if let Some(custom) = editor.active_level() {
        custom
    } else {
        match versus.kind {
            crate::versus::VersusKind::Deathmatch | crate::versus::VersusKind::BroDown => {
                load_versus_arena(&root, versus.arena_index)
            }
            crate::versus::VersusKind::Race => load_race_course(&root, versus.arena_index),
            crate::versus::VersusKind::Off => match extra.kind {
                ExtraModeKind::ExplosionRun => load_race_course(&root, extra.course_index),
                ExtraModeKind::SuicideHorde => load_versus_arena(&root, extra.course_index),
                ExtraModeKind::Off => load_campaign_level(&root, *campaign_kind, campaign.index),
            },
        }
    };
    menu_state.selected_mission = campaign.index;
    trigger_rt.reset(&level.triggers, false);
    let bg = L1Background::load_for_level(&root, &level, &mut images);
    let terrain_art = L1TerrainSprites::load_for_level(&root, &level, &mut images);
    let bro_id = std::env::var("BF_BRO")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .or_else(|| {
            level
                .meta
                .forced_bros()
                .iter()
                .find_map(|&ht| assets::hero_type_to_bro_id(ht as i32))
        })
        .unwrap_or(0);
    let bro_def = *bro_defs::by_id(bro_id).unwrap_or(&bro_defs::BROS[0]);
    let saved = load_initial_save();
    let settings = saved
        .as_ref()
        .map(|s| GameSettings {
            volume_pct: s.volume_pct,
            mode: s.mode,
            keys: s.keys,
        })
        .unwrap_or_default();
    let progress = saved
        .as_ref()
        .map(|s| CampaignProgress {
            completed_missions: s.completed_missions.clone(),
            arcade_level: s.arcade_level,
            truck: s.truck,
            dirty: false,
        })
        .unwrap_or_default();
    let grid = TerrainGrid::load_for_campaign(&level, &progress, settings.mode, false);
    let terrain_hp = TerrainHealth::from_grid(&grid);
    let rambro = PlayerSprites::load(&root, &mut images, &bro_def);
    let hud_sprites = HudSprites::load(&root, &mut images, &bro_def);
    let doodads = DoodadSprites::load_for_level(&root, &level, &grid, &mut images);
    let interactive_sprites = InteractiveSprites::load_for_level(&root, &level, &grid, &mut images);
    let final_boss_sprites = FinalBossSprites::load_for_level(&root, &level, &mut images);
    let extraction_sprites = ExtractionSprites::load_with_doodads(&root, &mut images, &doodads);
    let vfx_sprites = VfxSprites::load(&root, &mut images);
    let menu_assets = MenuAssets::load(&root, &mut images);
    let sound_bank = SoundBank::load(&asset_server);
    commands.insert_resource(CountdownArt::load(&root, &mut images));
    commands.insert_resource(SupplySprites::load(&root, &mut images));

    // Optional static camera override (`BF_CAM="x,y"`) is applied immediately
    // on startup so parallax layers initialise at the exact capture coordinates.
    let initial_cam = std::env::var("BF_CAM")
        .ok()
        .and_then(|spec| {
            let (x, y) = spec.split_once(',')?;
            Some(Vec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .unwrap_or_else(|| level.initial_camera());

    let offscreen = std::env::var("BF_SCREENSHOT").ok().map(|path| {
        let (w, h) = (1728u32, 990u32);
        let mut image = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = images.add(image);
        let target = RenderTarget::Image(ImageRenderTarget {
            handle: handle.clone(),
            scale_factor: 1.0,
        });
        commands.insert_resource(OffscreenShot { handle, path });
        target
    });

    let projection = Projection::Orthographic(OrthographicProjection {
        // CameraController.DefaultHalfWidth = 227 → 454 world units wide.
        scaling_mode: ScalingMode::FixedHorizontal {
            viewport_width: VIEW_HALF_WIDTH * 2.0,
        },
        ..OrthographicProjection::default_2d()
    });
    let mut cam_cmd = commands.spawn((
        Camera2d,
        Layer::Front.camera(),
        Layer::Front.mask(),
        // The quality settings of the original have no antialiasing either.
        Msaa::Off,
        projection.clone(),
        ParallaxCamera,
        DistortionUniform::default(),
        Transform::from_xyz(initial_cam.x, initial_cam.y, 0.0),
    ));
    if let Some(target) = &offscreen {
        cam_cmd.insert(target.clone());
    }
    let cam_entity = cam_cmd.id();
    spawn_other_cameras(&mut commands, cam_entity, &projection, offscreen.as_ref());

    let player_count = if is_versus {
        initial_player_count().max(2)
    } else {
        initial_player_count()
    };
    let start_lives = if is_versus {
        versus.starting_lives()
    } else {
        1
    };
    if is_versus {
        let mut mask = [false; crate::coop::MAX_LOCAL_PLAYERS];
        for entry in mask.iter_mut().take(player_count) {
            *entry = true;
        }
        let kind = versus.kind;
        versus.reset_round(kind, mask);
    }
    let roster = CoopRoster::with_players(player_count, start_lives);
    let input_slots = initial_input_slots(player_count);
    let mut coop_art = CoopArt::default();
    let arena_spawns = level.spawn_points();

    spawn_hud(
        &mut commands,
        cam_entity,
        &hud_sprites,
        player::starting_ammo(&bro_def) as usize,
        roster.lives(0) as usize,
    );
    spawn_background(&mut commands, &bg, &level, initial_cam);
    spawn_terrain(&mut commands, &terrain_art, &grid, &level);
    if !uses_arena_spawns {
        spawn_intro_for_level(
            &mut commands,
            &terrain_art,
            Some(&extraction_sprites),
            &grid,
            &level,
        );
        spawn_player(&mut commands, &rambro, &level, &bro_def);
    } else {
        player::spawn_player_for_slot(
            &mut commands,
            &rambro,
            &level,
            &bro_def,
            PlayerSlot::P1,
            Some(arena_spawns[0]),
            false,
        );
    }
    for slot in 1..player_count {
        let slot_u8 = slot as u8;
        let def = initial_bro_for_slot(slot_u8, bro_def.id);
        let slot_sprites = PlayerSprites::load_for_slot(&root, &mut images, &def, slot_u8);
        let slot_hud = HudSprites::load(&root, &mut images, &def);
        let color = roster.color(slot_u8);
        let spawn_override = uses_arena_spawns.then(|| arena_spawns[slot % arena_spawns.len()]);
        spawn_player_for_slot(
            &mut commands,
            &slot_sprites,
            &level,
            &def,
            PlayerSlot(slot_u8),
            spawn_override,
            !uses_arena_spawns,
        );
        spawn_player_hud(
            &mut commands,
            cam_entity,
            &slot_hud,
            PlayerSlot(slot_u8),
            color,
            player::starting_ammo(&def) as usize,
            roster.lives(slot_u8) as usize,
        );
        coop_art.set_slot(slot_u8, def, slot_sprites, slot_hud);
    }
    commands.insert_resource(roster);
    commands.insert_resource(input_slots);
    commands.insert_resource(coop_art);
    spawn_doodads(&mut commands, &doodads, &terrain_art, &grid, &level);
    spawn_world_hazards_and_bosses(
        &mut commands,
        &doodads,
        Some(&extraction_sprites),
        &grid,
        &level,
    );
    spawn_interactive_and_bosses(&mut commands, &interactive_sprites, &grid, &level);
    spawn_final_bosses(
        &mut commands,
        &final_boss_sprites,
        &doodads,
        Some(&extraction_sprites),
        &grid,
        &level,
    );
    commands.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    commands.insert_resource(interactive_sprites);
    commands.insert_resource(final_boss_sprites);
    // `level` is moved into a resource after spawning all world content.
    commands.insert_resource(bg);
    commands.insert_resource(terrain_art);
    commands.insert_resource(rambro);
    let unlocks = if let Some(ref s) = saved {
        player::BroUnlocks::from_save(
            s.freed_bros,
            s.unlocked.clone(),
            s.yet_to_be_played.clone(),
            bro_def.id,
        )
    } else {
        player::BroUnlocks::new_with_starting(bro_def.id)
    };
    spawn_level_force_fields(
        &mut commands,
        field_art.as_deref(),
        &level,
        settings.mode.is_hard(),
    );
    commands.insert_resource(ActiveBroDef(bro_def));
    commands.insert_resource(unlocks);
    commands.insert_resource(settings);
    commands.insert_resource(progress);
    commands.insert_resource(PlayerLives(start_lives as u32));
    commands.insert_resource(PendingBroSwitch::default());
    commands.insert_resource(CutsceneQueue(
        std::env::var("BF_CUTSCENE")
            .ok()
            .and_then(|v| v.parse().ok()),
    ));
    commands.insert_resource(CutsceneState::default());
    let mut seen_intros = SeenIntros::default();
    if let Some(slot) = seen_intros.0.get_mut(bro_def.id) {
        *slot = true;
    }
    commands.insert_resource(seen_intros);
    commands.insert_resource(hud_sprites);
    commands.insert_resource(doodads);
    commands.insert_resource(extraction_sprites);
    commands.insert_resource(ExtractionState::default());
    commands.insert_resource(vfx_sprites);
    commands.insert_resource(menu_assets);
    commands.insert_resource(CameraShake::default());
    commands.insert_resource(TimeSlow::default());
    commands.insert_resource(ActiveSpecialBuffs::default());
    commands.insert_resource(CoopBuffs::default());
    commands.insert_resource(StrikeHits::default());
    commands.insert_resource(sound_bank);
    commands.insert_resource(MusicState::default());
    commands.insert_resource(grid);
    commands.insert_resource(terrain_hp);
    commands.insert_resource(ParallaxXOffset::default());
    commands.insert_resource(MissionFail::default());
    commands.insert_resource(TerrainDirty::default());
    commands.insert_resource(level);
}
