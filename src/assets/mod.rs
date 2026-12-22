pub mod animation;
pub mod audio;
pub mod environment;
pub mod l1;
pub mod level1_prefabs;
pub mod portraits;
pub(crate) mod rescue;
pub mod sprites;
pub mod vfx;

use bevy::prelude::*;

pub use audio::SoundBank;
pub use portraits::PortraitBank;
pub use sprites::GameSprites;

pub struct AssetsPlugin;

impl Plugin for AssetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, (setup_sprites, setup_sounds))
            .add_systems(Update, audio::sync_audio_and_music);
    }
}

fn setup_sprites(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let root = sprites::local_assets_dir();
    let bank = sprites::load_all_sprites(&root, &mut images);
    let portraits = PortraitBank::load(&root);
    commands.insert_resource(bank);
    commands.insert_resource(portraits);
}

fn setup_sounds(mut commands: Commands, mut audio_assets: ResMut<Assets<AudioSource>>) {
    let root = sprites::local_assets_dir();
    let bank = audio::load_all_sounds(&root, &mut audio_assets);
    commands.insert_resource(bank);
}
