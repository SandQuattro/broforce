mod debug;
mod schedule;
mod setup;
mod window;

use bevy::{
    core_pipeline::fullscreen_material::FullscreenMaterialPlugin, prelude::*,
    sprite_render::Material2dPlugin,
};

use crate::alarm_wave::AlarmWavePlugin;
use crate::alarms::Alert;
use crate::alien_war::Sides;
use crate::assets::local_assets_dir;
use crate::audio::{ClipSfx, Sfx, SfxAt};
use crate::blows::DoodadBlow;
use crate::boss_cutscene::{BossCard, EvilFlagMaterial};
use crate::bosses::PilotedMech;
use crate::brotality::Brotality;
use crate::countdown::Countdown;
use crate::credits::Credits;
use crate::doodads::BlindPulse;
use crate::exit_portal::PortalPlugin;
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
use crate::level::{RestartPoint, initial_campaign_state};
use crate::menu::{MenuState, MissionStats, initial_game_screen};
use crate::player::{
    AcidExplosion, EnemyExplosion, Explosion, FreezePulse, GrenadeBlast, MissileHit,
    NoisyExplosion, PanicPulse, PipeBlast, WreckBlast,
};
use crate::sky_portal::SkyPortalPlugin;
use crate::terrain::{BarrelPushState, OneWayPlatforms};
use crate::triggers::{LevelCue, TriggerRuntime};
use crate::vfx::{DistortionUniform, DistortionWaves, VfxEvent};
use crate::world_map::WorldMapPlugin;

pub fn run() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(bevy::asset::AssetPlugin {
                // Resolve `local/audio/...` against the repository `assets/`
                // directory even when launching the binary from `target/`.
                file_path: std::fs::canonicalize(
                    local_assets_dir()
                        .parent()
                        .unwrap_or_else(|| std::path::Path::new("assets")),
                )
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| "assets".into()),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Broforce".into(),
                    resolution: (1280, 720).into(),
                    mode: window::initial_window_mode(),
                    ..default()
                }),
                ..default()
            })
            .set(ImagePlugin::default_nearest()),
    )
    .add_plugins(FullscreenMaterialPlugin::<DistortionUniform>::default())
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
    .init_resource::<OneWayPlatforms>()
    .init_resource::<RestartPoint>()
    .init_resource::<Countdown>()
    .init_resource::<LevelFails>()
    .init_resource::<BarrelPushState>()
    .init_resource::<PilotedMech>()
    .init_resource::<Sides>()
    .init_resource::<DistortionWaves>()
    .init_resource::<MenuState>()
    .init_resource::<MissionStats>()
    .init_resource::<TriggerRuntime>()
    .init_resource::<Brotality>()
    .init_resource::<BossCard>()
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
    .add_message::<SfxAt>()
    .add_message::<ClipSfx>()
    .add_message::<Tread>()
    .add_message::<VfxEvent>()
    .add_message::<LevelCue>()
    .add_message::<Alert>()
    .add_message::<Whisper>()
    .add_systems(Startup, (window::maximize_window, setup::setup));

    schedule::register_update_systems(&mut app);
    app.run();
}
