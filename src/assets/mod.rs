pub mod animation;
pub mod audio;
pub mod environment;
pub mod portraits;
pub mod sprites;
pub mod vfx;

use bevy::prelude::*;

pub use audio::SoundBank;
pub use sprites::GameSprites;

pub struct AssetsPlugin;

impl Plugin for AssetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, (setup_sprites, setup_sounds))
            .add_systems(Update, audio::sync_audio_and_music);
    }
}

fn setup_sprites(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let bank = sprites::generate_all_sprites(&mut images);
    commands.insert_resource(bank);
}

fn setup_sounds(mut commands: Commands, mut audio_assets: ResMut<Assets<AudioSource>>) {
    let bank = audio::generate_all_sounds(&mut audio_assets);
    commands.insert_resource(bank);
}
