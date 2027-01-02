mod debug;
mod schedule;
mod setup;

use bevy::{
    asset::{AssetMetaCheck, io::AssetSourceBuilder},
    prelude::*,
    sprite_render::Material2dPlugin,
};
use platformer_core::remote_assets::{AssetBootstrapPlugin, AssetState};
use platformer_core::window::WindowControlsPlugin;
#[cfg(not(target_arch = "wasm32"))]
use platformer_core::window::initial_window_mode;

use crate::alarm_wave::AlarmWavePlugin;
use crate::alarms::Alert;
use crate::alien_war::Sides;
use crate::assets::{
    LoadGameArt, asset_spec, mark_local_audio_source_registered, set_asset_root, shaders_assets_dir,
};
use crate::audio::{ClipSfx, Sfx, SfxAt, Voices};
use crate::blows::DoodadBlow;
use crate::boss_cutscene::{BossCard, EvilFlagMaterial, load_evil_flag};
use crate::bosses::PilotedMech;
use crate::brotality::Brotality;
use crate::coop::{
    CoopArt, CoopInputs, CoopPendingSwitches, CoopReviveQueue, CoopRoster, LocalInputSlots,
};
use crate::countdown::Countdown;
use crate::credits::Credits;
use crate::doodads::BlindPulse;
use crate::editor::initial_editor_state;
use crate::exit_portal::PortalPlugin;
use crate::extra_modes::{initial_extra_mode, initial_film_mode};
use crate::flight::Flight;
use crate::flow::LevelFails;
use crate::footsteps::Tread;
use crate::force_field::ForceFieldPlugin;
use crate::glow::GlowPlugin;
use crate::grade::GradePlugin;
use crate::hearing::Whisper;
use crate::heat_haze::HeatHazePlugin;
use crate::input::PlayerInput;
use crate::layers::LayersPlugin;
use crate::level::{RestartPoint, initial_campaign_kind, initial_campaign_state};
use crate::menu::{JoinLobbyState, MenuState, MissionStats, initial_game_screen};
use crate::net::initial_net_session;
use crate::net::mirror::capture::Stagehand;
use crate::net::mirror::shapes::Shapes;
use crate::net::mirror::show::Mirror;
use crate::player::{
    AcidExplosion, EnemyExplosion, Explosion, FreezePulse, GrenadeBlast, MissileHit,
    NoisyExplosion, PanicPulse, PipeBlast, WreckBlast,
};
use crate::sky_portal::SkyPortalPlugin;
use crate::terrain::{BarrelPushState, OneWayPlatforms};
use crate::triggers::{LevelCue, TriggerRuntime};
use crate::versus::{HeroSelectState, initial_versus_state};
use crate::vfx::{DistortionRenderPlugin, DistortionWaves, VfxEvent};
use crate::world_map::WorldMapPlugin;

pub fn run() {
    #[cfg(target_arch = "wasm32")]
    let local_audio_root = "web-assets".to_owned();
    #[cfg(not(target_arch = "wasm32"))]
    let local_audio_root = {
        let (resolved_root, _) = asset_spec().resolve_dir();
        let abs_root = if resolved_root.is_absolute() {
            resolved_root
        } else if let Ok(cwd) = std::env::current_dir() {
            cwd.join(resolved_root)
        } else {
            resolved_root
        };
        std::fs::canonicalize(&abs_root)
            .unwrap_or(abs_root)
            .to_string_lossy()
            .into_owned()
    };

    let mut app = App::new();
    app.register_asset_source(
        "local",
        AssetSourceBuilder::platform_default(&local_audio_root, None),
    );
    mark_local_audio_source_registered();
    #[cfg(target_arch = "wasm32")]
    let primary_window = Window {
        title: "Broforce".into(),
        canvas: Some("#broforce-canvas".into()),
        fit_canvas_to_parent: true,
        prevent_default_event_handling: true,
        ..default()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let primary_window = Window {
        title: "Broforce".into(),
        resolution: (1280, 720).into(),
        mode: initial_window_mode("BF_FULLSCREEN", Some("BF_SCREENSHOT")),
        ..default()
    };
    app.add_plugins(
        DefaultPlugins
            .set(bevy::asset::AssetPlugin {
                // Keep `shaders/*.wgsl` resolvable even when launching from `target/`
                // or a portable bundle, while game audio uses the `"local://"` source.
                file_path: shaders_assets_dir(),
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(primary_window),
                ..default()
            })
            .set(ImagePlugin::default_nearest()),
    );
    add_game(&mut app);
    app.run();
}

/// The game itself, on top of the plugins of the engine.
fn add_game(app: &mut App) {
    app.add_plugins(WindowControlsPlugin::maximized())
        .add_plugins(AssetBootstrapPlugin::new(asset_spec()).on_ready(set_asset_root))
        .add_plugins(DistortionRenderPlugin)
        .add_plugins(Material2dPlugin::<EvilFlagMaterial>::default())
        .add_plugins((
            LayersPlugin,
            HeatHazePlugin,
            GradePlugin,
            GlowPlugin,
            ForceFieldPlugin,
            PortalPlugin,
            SkyPortalPlugin,
            AlarmWavePlugin,
            WorldMapPlugin,
        ))
        .init_resource::<PlayerInput>()
        .init_resource::<LocalInputSlots>()
        .init_resource::<CoopInputs<PlayerInput>>()
        .init_resource::<CoopRoster>()
        .init_resource::<CoopArt>()
        .init_resource::<CoopPendingSwitches>()
        .init_resource::<CoopReviveQueue>()
        .init_resource::<OneWayPlatforms>()
        .init_resource::<RestartPoint>()
        .init_resource::<Countdown>()
        .init_resource::<LevelFails>()
        .init_resource::<BarrelPushState>()
        .init_resource::<PilotedMech>()
        .init_resource::<Sides>()
        .init_resource::<DistortionWaves>()
        .init_resource::<MenuState>()
        .init_resource::<JoinLobbyState>()
        .init_resource::<HeroSelectState>()
        .insert_resource(initial_versus_state())
        .insert_resource(initial_extra_mode())
        .insert_resource(initial_film_mode())
        .insert_resource(initial_editor_state())
        .insert_resource(initial_net_session())
        .init_resource::<Stagehand>()
        .init_resource::<Mirror>()
        .init_resource::<Shapes>()
        .init_resource::<MissionStats>()
        .init_resource::<TriggerRuntime>()
        .init_resource::<Brotality>()
        .init_resource::<BossCard>()
        .insert_resource(initial_campaign_kind())
        .insert_resource(initial_campaign_state())
        .insert_resource(Flight::at_start())
        .insert_resource(Credits::at_start())
        .insert_resource(initial_game_screen())
        .add_message::<Explosion>()
        .add_message::<EnemyExplosion>()
        .add_message::<AcidExplosion>()
        .add_message::<PipeBlast>()
        .add_message::<GrenadeBlast>()
        .add_message::<WreckBlast>()
        .add_message::<NoisyExplosion>()
        .add_message::<BlindPulse>()
        .add_message::<FreezePulse>()
        .add_message::<PanicPulse>()
        .add_message::<MissileHit>()
        .add_message::<DoodadBlow>()
        .add_message::<Sfx>()
        .init_resource::<Voices>()
        .add_message::<SfxAt>()
        .add_message::<ClipSfx>()
        .add_message::<Tread>()
        .add_message::<VfxEvent>()
        .add_message::<LevelCue>()
        .add_message::<Alert>()
        .add_message::<Whisper>()
        .add_systems(
            OnEnter(AssetState::Ready),
            load_evil_flag.in_set(LoadGameArt),
        )
        .add_systems(OnEnter(AssetState::Ready), setup::setup.after(LoadGameArt));

    schedule::register_update_systems(app);
}

/// The whole game without a window, a graphics card, or sound.
#[cfg(test)]
pub(crate) fn headless() -> App {
    use bevy::audio::AudioPlugin;
    use bevy::render::RenderPlugin;
    use bevy::render::settings::{RenderCreation, WgpuSettings};
    use bevy::window::ExitCondition;
    use bevy::winit::WinitPlugin;

    let mut app = App::new();
    app.register_asset_source(
        "local",
        AssetSourceBuilder::platform_default("assets/local", None),
    );
    let nothing = WgpuSettings {
        backends: None,
        ..default()
    };
    app.add_plugins(
        DefaultPlugins
            .build()
            .disable::<bevy::log::LogPlugin>()
            .set(bevy::asset::AssetPlugin {
                file_path: shaders_assets_dir(),
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    resolution: (1280, 720).into(),
                    ..default()
                }),
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(nothing)),
                ..default()
            })
            .set(ImagePlugin::default_nearest())
            .disable::<WinitPlugin>()
            .disable::<AudioPlugin>(),
    );
    app.init_asset::<AudioSource>();
    add_game(&mut app);
    app.finish();
    app.cleanup();
    // Many of these games run side by side, each within its own thread.
    for (_, schedule) in app.world_mut().resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}
