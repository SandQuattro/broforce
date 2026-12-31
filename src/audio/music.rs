//! Dynamic background music state machine ([`MusicState`], [`MusicTrack`]) and
//! per-frame track switching / fade system ([`update_music`]).

use bevy::audio::{AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings, Volume};
use bevy::prelude::*;

use crate::beefy_satan::Satan;
use crate::doodads::PureEvil;
use crate::enemies::Terrorcopter;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::menu::GameScreen;
use crate::player::{Player, SPRITE_OFFSET_Y};
use crate::save::GameSettings;
use crate::triggers::LevelCue;

use super::sfx::SoundBank;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicTrack {
    #[default]
    None,
    Menu,
    Action,
    Boss,
    Victory,
    Silent,
    /// The fight with Satan, the way to him, and the run from his end.
    Satan,
    SatanChant,
    /// `BossPulseType.Hell` (`Satan` pulse, `LevelEvent(17, 9)`).
    HellPulse,
    HellChase,
    /// `BossPulseType.Mech` (`Goliath` pulse, e.g. `Ziplines` `Ominous` trigger).
    MechPulse,
    /// `BossPulseType.Soldier` (`Dolph` pulse, e.g. `alien8 and cliff chase` `Music Creepy`).
    SoldierPulse,
    /// `MusicType.Alien` (`Alien - High Intensity (LOOP)`, `music = 6`).
    Alien,
    /// `BossPulseType.AlienCreepy` (`Firstwurm`, `LevelEvent(17, 12)`).
    AlienCreepy,
    /// `BossPulseType.Alien` (`Alien Pulse`, `LevelEvent(17, 8)`).
    AlienPulse,
    /// `BossMusicType.Alien` / `Default` on Alien levels (`Alien - Boss Fight (TO USE)`).
    AlienBoss,
    /// `BossPulseType.BattleStation` (`Swiss Army` pulse, `LevelEvent(17, 6)`).
    SwissArmyPulse,
    /// `BossMusicType.Forest` (`Boss Fight ALPHA - Full`, `LevelEvent(3, 4)`).
    ForestBoss,
    /// `BossPulseType.StarSpangledBanner` (`WM_Whitehouse`, `LevelEvent(17, 11)`).
    StarSpangledBanner,
    /// `BossPulseType.War` (`Heavy` pulse, `LevelEvent(17, 7)`).
    WarPulse,
    /// `MusicType.Desert` (`Desert High Intensity (Master)`, `music = 10` or default on `BiomeTheme::Desert`).
    Desert,
    /// `BossPulseType.MuscleTemple` (`Muscle Temple (Master)`, `LevelEvent(17, 16)`).
    MuscleTemplePulse,
    /// `BossMusicType.Desert` (`Boss Fight DELTA - Full`).
    DesertBoss,
}

#[derive(Resource, Default)]
pub struct MusicState {
    pub current: MusicTrack,
    /// The track of the last event of the level.
    ordered: Option<MusicTrack>,
    /// How much of the volume is gone, and how fast it goes.
    pub(super) hush: f32,
    fade: f32,
}

#[derive(Component)]
pub struct MusicPlayer;

/// Of the helicopter on the mission screen.
#[derive(Component)]
pub struct HeliLoopAudio;

impl MusicState {
    /// `SwitchToBossMusic` (3), `SwitchToOminousMusic` (17), `FadeInMusic` (11),
    /// `FadeOutMusic` (12).
    fn order(
        &mut self,
        cue: &LevelCue,
        has_satan: bool,
        has_fade_in: bool,
        is_alien: bool,
        is_hell: bool,
        is_desert: bool,
    ) {
        let (track, hush, fade) = match (cue.kind, cue.arg) {
            (3, 20) if has_satan => (Some(MusicTrack::Satan), 0.0, 0.0),
            (3, 10) => (Some(MusicTrack::AlienBoss), 0.0, 0.0),
            (3, 4) => (Some(MusicTrack::ForestBoss), 0.0, 0.0),
            (3, 0) if is_alien => (Some(MusicTrack::AlienBoss), 0.0, 0.0),
            (3, 0) if is_desert => (Some(MusicTrack::DesertBoss), 0.0, 0.0),
            (3, 0) => (Some(MusicTrack::Boss), 0.0, 0.0),
            // `fadeSpeed` of 0.02 up to 0.66 of the volume of 0.3.
            (17, 6) => (Some(MusicTrack::SwissArmyPulse), 1.0, -0.1),
            (17, 9) => (Some(MusicTrack::HellPulse), 1.0, -0.1),
            (17, 10) => (Some(MusicTrack::SatanChant), 1.0, -0.1),
            (17, 13) if has_satan || is_hell => (Some(MusicTrack::HellChase), 0.0, 0.0),
            (17, 12) => (Some(MusicTrack::AlienCreepy), 1.0, -0.1),
            (17, 8) => (Some(MusicTrack::AlienPulse), 0.0, 0.0),
            (17, 1) => (Some(MusicTrack::MechPulse), 0.0, 0.0),
            (17, 0) => (Some(MusicTrack::SoldierPulse), 1.0, -0.1),
            (17, 7) => (Some(MusicTrack::WarPulse), 0.0, 0.0),
            (17, 11) => (Some(MusicTrack::StarSpangledBanner), 0.0, 0.0),
            (17, 14) => (Some(MusicTrack::Victory), 0.0, 0.0),
            (17, 16) => (Some(MusicTrack::MuscleTemplePulse), 1.0, -0.1),
            // `Sound.FadeInMusic`: `fadeSpeed = musicVolume`.
            (11, _) => (self.ordered, self.hush, -1.0),
            (12, _)
                if has_satan
                    || has_fade_in
                    || is_alien
                    || is_hell
                    || is_desert
                    || self.ordered.is_some() =>
            {
                (self.ordered, self.hush, 0.5)
            }
            _ => return,
        };
        (self.ordered, self.hush, self.fade) = (track, hush, fade);
    }

    /// `Sound.FadeOutMusic`.
    pub fn fade_out(&mut self) {
        self.fade = 0.5;
    }

    #[cfg(test)]
    pub fn is_fading(&self) -> bool {
        self.fade > 0.0
    }

    #[cfg(test)]
    pub fn hush(&self) -> f32 {
        self.hush
    }
}

/// Manages looping level/boss music and the one-shot victory fanfare.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_music(
    time: Res<Time>,
    mut commands: Commands,
    mut cues: MessageReader<LevelCue>,
    satan: Query<(), With<Satan>>,
    bank: Option<Res<SoundBank>>,
    mut state: ResMut<MusicState>,
    settings: Option<Res<GameSettings>>,
    screen: Option<Res<GameScreen>>,
    level: Option<Res<crate::level::LevelData>>,
    fail: Res<MissionFail>,
    extraction: Res<ExtractionState>,
    player_q: Query<&Transform, With<Player>>,
    evil_q: Query<(&PureEvil, &Transform)>,
    kopter_q: Query<&Terrorcopter>,
    mut music_q: Query<(Entity, Option<&mut AudioSink>), With<MusicPlayer>>,
) {
    let Some(bank) = bank else {
        return;
    };
    let vol_scale = settings.as_deref().map(|s| s.volume_scale()).unwrap_or(1.0);
    let track_base_vol = |t: MusicTrack| match t {
        MusicTrack::Menu
        | MusicTrack::Boss
        | MusicTrack::AlienBoss
        | MusicTrack::ForestBoss
        | MusicTrack::DesertBoss => 0.32,
        MusicTrack::Action | MusicTrack::Desert => 0.28,
        MusicTrack::Alien => 0.35,
        MusicTrack::Victory => 0.55,
        MusicTrack::Satan | MusicTrack::HellChase => 0.47,
        MusicTrack::StarSpangledBanner => 0.45,
        MusicTrack::SatanChant
        | MusicTrack::HellPulse
        | MusicTrack::MechPulse
        | MusicTrack::SoldierPulse
        | MusicTrack::AlienCreepy
        | MusicTrack::AlienPulse
        | MusicTrack::SwissArmyPulse
        | MusicTrack::WarPulse
        | MusicTrack::MuscleTemplePulse => 0.31,
        MusicTrack::Silent | MusicTrack::None => 0.0,
    };
    let has_satan = !satan.is_empty();
    let is_alien = level.as_deref().is_some_and(|l| l.meta.music == 6);
    let is_hell = level
        .as_deref()
        .is_some_and(|l| l.biome_theme() == crate::level::BiomeTheme::Hell);
    let is_desert = level.as_deref().is_some_and(|l| {
        l.meta.music == 10
            || (l.meta.music == 0 && l.biome_theme() == crate::level::BiomeTheme::Desert)
    });
    let has_fade_in = level.as_deref().is_some_and(|l| {
        l.triggers.iter().any(|t| {
            t.actions.iter().any(|a| {
                matches!(
                    a,
                    crate::level::TriggerActionDef::LevelEvent {
                        action_type: 11 | 17,
                        ..
                    }
                )
            })
        })
    });
    for cue in cues.read() {
        state.order(cue, has_satan, has_fade_in, is_alien, is_hell, is_desert);
    }
    state.hush = (state.hush + state.fade * time.delta_secs()).clamp(0.0, 1.0);
    let shows = |wanted| screen.as_deref() == Some(&wanted);
    let on_menu = shows(GameScreen::MainMenu);
    // They bring their own music.
    let on_the_way =
        shows(GameScreen::Flight) || shows(GameScreen::Map) || shows(GameScreen::Credits);
    let near_boss = !on_menu
        && (kopter_q.iter().any(|k| !k.dead && k.alerted)
            || player_q.single().ok().is_some_and(|ptf| {
                let feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                evil_q.iter().any(|(e, etf)| {
                    if !e.alive {
                        return false;
                    }
                    let d = etf.translation.truncate() - feet;
                    d.x.abs() < 240.0 && d.y.abs() < 120.0
                })
            }));

    let desired = if on_menu {
        MusicTrack::Menu
    } else if fail.active || on_the_way {
        MusicTrack::Silent
    } else if extraction.is_over() {
        MusicTrack::Victory
    } else if let Some(track) = state.ordered {
        track
    } else if near_boss {
        MusicTrack::Boss
    } else if level.as_deref().is_some_and(|l| l.meta.music == 9) {
        MusicTrack::Silent
    } else if level.as_deref().is_some_and(|l| l.meta.music == 6) {
        MusicTrack::Alien
    } else if is_desert {
        MusicTrack::Desert
    } else {
        MusicTrack::Action
    };

    if desired == MusicTrack::Victory && desired != state.current {
        (state.hush, state.fade) = (0.0, 0.0);
    }
    let volume = Volume::Linear(track_base_vol(desired) * vol_scale * (1.0 - state.hush));
    if desired != state.current {
        for (e, _) in &music_q {
            commands.entity(e).try_despawn();
        }
        state.current = desired;
        let clip = match desired {
            MusicTrack::Menu => Some(&bank.music_menu),
            MusicTrack::Action => Some(&bank.music_action),
            MusicTrack::Boss => Some(&bank.music_boss),
            MusicTrack::Victory => Some(&bank.music_victory),
            MusicTrack::Satan => Some(&bank.music_satan),
            MusicTrack::SatanChant => Some(&bank.music_satan_chant),
            MusicTrack::HellPulse => Some(&bank.music_hell_pulse),
            MusicTrack::HellChase => Some(&bank.music_hell_chase),
            MusicTrack::MechPulse => Some(&bank.music_mech_pulse),
            MusicTrack::SoldierPulse => Some(&bank.music_soldier_pulse),
            MusicTrack::Alien => Some(&bank.music_alien),
            MusicTrack::AlienCreepy => Some(&bank.music_alien_creepy),
            MusicTrack::AlienPulse => Some(&bank.music_alien_pulse),
            MusicTrack::AlienBoss => Some(&bank.music_alien_boss),
            MusicTrack::SwissArmyPulse => Some(&bank.music_swiss_army_pulse),
            MusicTrack::ForestBoss => Some(&bank.music_forest_boss),
            MusicTrack::StarSpangledBanner => Some(&bank.music_star_spangled),
            MusicTrack::WarPulse => Some(&bank.music_war_pulse),
            MusicTrack::Desert => Some(&bank.music_desert),
            MusicTrack::MuscleTemplePulse => Some(&bank.music_muscle_temple_pulse),
            MusicTrack::DesertBoss => Some(&bank.music_desert_boss),
            MusicTrack::Silent | MusicTrack::None => None,
        };
        let playback = match desired {
            MusicTrack::Victory => PlaybackSettings::ONCE,
            _ => PlaybackSettings::LOOP,
        };
        if let Some(clip) = clip {
            commands.spawn((
                AudioPlayer::new(clip.clone()),
                playback.with_volume(volume),
                MusicPlayer,
            ));
        }
    } else if state.fade != 0.0 || settings.as_ref().is_some_and(|s| s.is_changed()) {
        for (_, sink) in &mut music_q {
            if let Some(mut s) = sink {
                s.set_volume(volume);
            }
        }
    }
}
