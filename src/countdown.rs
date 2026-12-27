//! The start of a level (`HeroController.DoCountDown`): the bar with "3 2 1 GO!"
//! (`InfoBar`) and the voice of the `Announcer`.

use std::path::Path;

use bevy::audio::{AudioPlayer, PlaybackSettings, Volume};
use bevy::prelude::*;

use crate::assets::{bro_audio, load_image};
use crate::audio::SoundBank;
use crate::cutscene::CutsceneState;
use crate::flow::LevelFails;
use crate::hud::K;
use crate::level::{CAMPAIGN_MISSIONS, CampaignState};
use crate::parallax::ParallaxCamera;
use crate::save::GameSettings;
use crate::vfx::next_unit;

const MAX_DT: f32 = 0.0334;

/// The pictures of `scripts/extract_countdown.py`: "3", "2", "1", and the words
/// that a clip of `ANNOUNCER_GO` says.
const WORDS: usize = 6;
const GO: usize = 3;
const LETS_GO: usize = 4;
const GO_GO_GO: usize = 5;
const SAID: [usize; 5] = [GO, LETS_GO, LETS_GO, GO_GO_GO, GO_GO_GO];

/// Seconds before every word, and how much longer a desperate voice takes.
const PAUSES: [f32; 4] = [0.2, 0.55, 0.35, 0.5];
const DESPERATE_PAUSES: [f32; 4] = [0.1, 0.2, 0.2, 0.2];
const NUMBERS: [(&[u16], &[u16]); GO] = [
    (
        bro_audio::ANNOUNCER_THREE,
        bro_audio::ANNOUNCER_THREE_DESPERATE,
    ),
    (bro_audio::ANNOUNCER_TWO, bro_audio::ANNOUNCER_TWO_DESPERATE),
    (bro_audio::ANNOUNCER_ONE, bro_audio::ANNOUNCER_ONE_DESPERATE),
];
/// 0.11 of the original, whose other phrases have 0.12.
const VOICE_VOLUME: f32 = 0.7;
/// The missions with which the campaigns of the original begin.
const FIRST_LEVELS: [&str; 5] = [
    "level1a",
    "level3b",
    "level_dogs",
    "level_city1",
    "level_burning1",
];

/// The bar on the camera of the HUD: its place, its height, and how far the middle
/// of a text is below its own.
const BAR: Vec3 = Vec3::new(9.0, 28.0, 520.0);
const BAR_WIDTH: f32 = 1000.0;
const BAR_HEIGHT: f32 = 24.0;
const TEXT_Y: f32 = -3.3;
/// One texel of a word.
const TEXEL: f32 = 1.1 * 45.0 / 168.0;
/// Where a word comes from, and where it goes.
const SLIDE: f32 = 100.0;

/// `HeroController.DoCountDown`.
#[derive(Resource, Default)]
pub struct Countdown {
    /// Seconds since the last word, and how many there were.
    clock: f32,
    words: usize,
    /// An encouragement instead of the numbers.
    silent: bool,
    /// The clip that comes some seconds later.
    late: Option<(u16, f32)>,
    /// The word for the bar, and how long it stays.
    shown: Option<(usize, f32)>,
    rng: u32,
}

impl Countdown {
    pub fn restart(&mut self) {
        *self = Self {
            rng: self.rng,
            ..default()
        };
    }

    fn pick(&mut self, len: usize) -> usize {
        (next_unit(&mut self.rng) * len as f32) as usize
    }
}

/// The clip of `Announcer.PlayGo` after `fails` failures.
fn pick_go(fails: u32, first: bool, rng: &mut u32) -> usize {
    let any = (next_unit(rng) * SAID.len() as f32) as usize;
    match fails {
        0 if first || next_unit(rng) > 0.7 => 0,
        0 => any % 3,
        1 => any,
        _ => 3 + any % 2,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_countdown(
    time: Res<Time>,
    mut commands: Commands,
    cutscene: Option<Res<CutsceneState>>,
    campaign: Res<CampaignState>,
    fails: Res<LevelFails>,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    mut countdown: ResMut<Countdown>,
) {
    if cutscene.is_some_and(|c| c.active) {
        return;
    }
    let volume = VOICE_VOLUME * settings.map_or(1.0, |s| s.volume_scale());
    let mut say = |clip: u16| {
        if let Some(bank) = bank.as_deref() {
            commands.spawn((
                AudioPlayer::new(bank.bank[clip as usize].clone()),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume)),
            ));
        }
    };
    let t = time.delta_secs().min(MAX_DT);
    if let Some((clip, wait)) = countdown.late.take() {
        if wait > t {
            countdown.late = Some((clip, wait - t));
        } else {
            say(clip);
        }
    }
    let word = countdown.words;
    if word == PAUSES.len() {
        return;
    }
    let count = fails.of(campaign.index);
    let desperate = count > 5;
    if word == 0 && countdown.clock == 0.0 {
        if countdown.rng == 0 {
            countdown.rng = time.elapsed().subsec_nanos();
        }
        countdown.silent = count > 8 && next_unit(&mut countdown.rng) < 0.65;
        if countdown.silent {
            let clips = bro_audio::ANNOUNCER_ENCOURAGEMENT;
            countdown.late = Some((clips[countdown.pick(clips.len())], 0.1));
        }
    }
    countdown.clock += t;
    let mut pause = PAUSES[word];
    if desperate && !countdown.silent {
        pause += DESPERATE_PAUSES[word];
    }
    if countdown.clock < pause {
        return;
    }
    countdown.clock -= pause;
    countdown.words += 1;
    if word < GO {
        countdown.shown = Some((word, 0.5));
        let (calm, worried) = NUMBERS[word];
        if !countdown.silent {
            say(if desperate {
                worried[count as usize % worried.len()]
            } else {
                calm[0]
            });
        }
        return;
    }
    let (clip, word) = if desperate {
        let clips = bro_audio::ANNOUNCER_GO_DESPERATE;
        (clips[count as usize % clips.len()], GO)
    } else {
        let first = FIRST_LEVELS.contains(&CAMPAIGN_MISSIONS[campaign.index].id);
        let clip = pick_go(count, first, &mut countdown.rng);
        (bro_audio::ANNOUNCER_GO[clip], SAID[clip])
    };
    countdown.shown = Some((word, 0.4));
    countdown.late = Some((clip, 0.3));
}

/// `InfoBar`: the black bar, with its text and its streaks as children.
#[derive(Component)]
pub struct InfoBar {
    /// Seconds that the word stands, and that it has been here.
    stay: f32,
    clock: f32,
    /// Seconds of opening. A new word does not start them again.
    opened: f32,
    /// How much faster the streaks are (`particleSpeedM`).
    rush: f32,
}

#[derive(Component)]
pub struct InfoText;

/// One ray of `raysOfLight`, with its speed.
#[derive(Component)]
pub struct InfoStreak(f32);

#[derive(Resource, Default)]
pub struct CountdownArt {
    bar: Handle<Image>,
    beam: Handle<Image>,
    words: [Handle<Image>; WORDS],
}

impl CountdownArt {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let mut load = |name: &str, linear| {
            images.add(load_image(root, &format!("props/{name}.rgba"), linear))
        };
        Self {
            bar: load("info_bar", false),
            beam: load("info_beam", false),
            words: std::array::from_fn(|i| load(&format!("countdown_{i}"), true)),
        }
    }
}

/// `InfoBar.AppearInternal` and `InfoBar.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_info_bar(
    time: Res<Time>,
    mut commands: Commands,
    mut countdown: ResMut<Countdown>,
    art: Res<CountdownArt>,
    camera: Query<Entity, With<ParallaxCamera>>,
    mut bars: Query<(Entity, &mut InfoBar, &mut Sprite), Without<InfoStreak>>,
    mut texts: Query<(Entity, &mut Transform), (With<InfoText>, Without<InfoStreak>)>,
    mut streaks: Query<(&InfoStreak, &mut Transform, &mut Sprite), Without<InfoText>>,
    mut streak_count: Local<usize>,
) {
    let t = time.delta_secs().min(MAX_DT);
    for (root, mut bar, mut look) in &mut bars {
        let tween = (bar.stay * 0.5).min(0.5);
        let fading = bar.clock - tween - bar.stay;
        let (open, slide, light, hurry);
        if bar.clock < tween {
            bar.opened += t;
            open = (bar.opened / tween).min(1.0);
            slide = Some((0.0, 18.0));
            light = 1.0;
            hurry = (1.0, 8.0);
        } else if fading < 0.0 {
            open = 1.0;
            slide = None;
            light = 1.0;
            hurry = (0.1, 15.0);
            if fading + t >= 0.0 {
                bar.opened = 0.0;
                bar.rush = 1.0;
            }
        } else {
            let gone = ((fading + t) / tween).min(1.0);
            open = 1.0 - gone;
            slide = Some((SLIDE, 8.0));
            light = 1.0 - (gone * 2.0).min(1.0);
            hurry = (1.0, 15.0);
        }
        look.custom_size = Some(Vec2::new(BAR_WIDTH, 1.0 + BAR_HEIGHT * open));
        for (_, mut place) in &mut texts {
            let x = &mut place.translation.x;
            *x = slide.map_or(0.0, |(to, pull)| x.lerp(to, t * pull));
        }
        for (streak, mut place, mut look) in &mut streaks {
            place.translation.x += streak.0 * (1.0 + bar.rush) * t;
            look.color = Color::WHITE.with_alpha(light);
        }
        bar.rush = bar.rush.lerp(hurry.0, t * hurry.1);
        bar.clock += t;
        if fading >= tween {
            commands.entity(root).despawn();
        }
    }

    let (Some((word, stay)), Ok(camera)) = (countdown.shown.take(), camera.single()) else {
        return;
    };
    for (text, _) in &texts {
        commands.entity(text).despawn();
    }
    let root = if let Ok((root, mut bar, _)) = bars.single_mut() {
        bar.stay = stay;
        bar.clock = 0.0;
        bar.rush = 0.5;
        root
    } else {
        let bar = InfoBar {
            stay,
            clock: 0.0,
            opened: 0.0,
            rush: 0.5,
        };
        let look = Sprite {
            image: art.bar.clone(),
            custom_size: Some(Vec2::new(BAR_WIDTH, 1.0)),
            ..default()
        };
        let place = Transform::from_translation(BAR * Vec3::new(K, K, 1.0));
        let place = place.with_scale(Vec3::new(K, K, 1.0));
        commands.spawn((bar, look, place, ChildOf(camera))).id()
    };
    commands.spawn((
        InfoText,
        Sprite::from_image(art.words[word].clone()),
        Transform::from_xyz(-SLIDE, TEXT_Y, 0.9).with_scale(Vec3::new(TEXEL, TEXEL, 1.0)),
        ChildOf(root),
    ));
    let mut unit = || next_unit(&mut countdown.rng);
    let gap = (300.0 + 330.0 * stay) / (6.0 + 5.0 * stay);
    for i in 0..(1.0 + stay * 8.0).ceil() as usize {
        *streak_count += 1;
        let pace = 1.5 + unit();
        let speed = 600.0 * pace;
        let x = -60.0 - stay * 100.0 - unit() * 50.0 - (10.0 + 40.0 * stay) * pace - gap * i as f32;
        let y = 8.0 - (*streak_count % 5) as f32 * 4.0 - 1.5 + unit() * 3.0;
        commands.spawn((
            InfoStreak(speed),
            Sprite {
                image: art.beam.clone(),
                custom_size: Some(Vec2::new(3.0 + 0.05 * speed, 1.0)),
                flip_x: true,
                ..default()
            },
            Transform::from_xyz(x, y, 0.1 + (*streak_count % 64) as f32 * 0.01),
            ChildOf(root),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::tests::silent_bank;
    use std::time::Duration;

    const STEP: f32 = 1.0 / 60.0;

    /// The second mission after `fails` failures.
    fn app(fails: u32) -> App {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.init_resource::<Countdown>();
        app.insert_resource(CampaignState { index: 1 });
        let mut failed = LevelFails::default();
        for _ in 0..fails {
            failed.add(1);
        }
        app.insert_resource(failed);
        app.insert_resource(silent_bank());
        let mut images = Assets::<Image>::default();
        app.insert_resource(CountdownArt {
            words: std::array::from_fn(|_| images.add(Image::default())),
            ..default()
        });
        app.world_mut()
            .spawn((ParallaxCamera, Transform::default()));
        let tick = |mut time: ResMut<Time>| time.advance_by(Duration::from_secs_f32(STEP));
        app.add_systems(Update, (tick, run_countdown, run_info_bar).chain());
        app
    }

    /// The word on the screen.
    fn word(app: &mut App) -> Option<usize> {
        let world = app.world_mut();
        let mut texts = world.query_filtered::<&Sprite, With<InfoText>>();
        let shown = texts.single(world).ok()?.image.clone();
        let words = &world.resource::<CountdownArt>().words;
        words.iter().position(|w| *w == shown)
    }

    fn voices(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&AudioPlayer>().iter(world).count()
    }

    fn height(app: &mut App) -> f32 {
        let world = app.world_mut();
        let mut bars = world.query_filtered::<&Sprite, With<InfoBar>>();
        let size = bars.single(world).map(|bar| bar.custom_size.unwrap().y);
        size.unwrap_or_default()
    }

    /// When every word came, and when the bar went away.
    fn timeline(app: &mut App) -> (Vec<(usize, f32)>, f32) {
        let mut seen: Vec<(usize, f32)> = Vec::new();
        for i in 1..300 {
            app.update();
            let now = i as f32 * STEP;
            match word(app) {
                Some(new) if seen.last().is_none_or(|(old, _)| *old != new) => {
                    seen.push((new, now));
                }
                None if seen.len() == 4 => return (seen, now),
                _ => {}
            }
        }
        panic!("the bar stays: {seen:?}");
    }

    #[track_caller]
    fn about(a: f32, b: f32) {
        assert!((a - b).abs() < 3.0 * STEP, "{a} instead of {b}");
    }

    #[test]
    fn three_two_one_go() {
        let mut app = app(0);
        let (seen, end) = timeline(&mut app);
        let words: Vec<usize> = seen.iter().map(|(w, _)| *w).collect();
        assert_eq!(words[..3], [0, 1, 2]);
        assert!((GO..=LETS_GO).contains(&words[3]), "{words:?}");
        for ((_, at), wanted) in seen.iter().zip([0.2, 0.75, 1.1, 1.6]) {
            about(*at, wanted);
        }
        about(end, 2.4);
        assert_eq!(voices(&mut app), 4);
        // The next attempt counts again.
        app.world_mut().resource_mut::<Countdown>().restart();
        assert_eq!(timeline(&mut app).0.len(), 4);
    }

    #[test]
    fn a_desperate_voice_is_slower() {
        let mut app = app(6);
        let (seen, _) = timeline(&mut app);
        assert_eq!(seen[3].0, GO);
        for ((_, at), wanted) in seen.iter().zip([0.3, 1.05, 1.6, 2.3]) {
            about(*at, wanted);
        }
    }

    #[test]
    fn a_new_word_does_not_open_the_bar_again() {
        let mut app = app(0);
        let mut heights = Vec::new();
        for _ in 0..150 {
            app.update();
            heights.push(height(&mut app));
        }
        let at = |time: f32| heights[(time / STEP).round() as usize - 1];
        assert!((at(0.33) - 13.0).abs() < 3.0, "half open: {}", at(0.33));
        for time in [0.5, 0.75, 0.8, 1.12, 1.62, 2.1] {
            assert_eq!(at(time), 25.0, "{time}");
        }
        assert!((at(2.3) - 13.0).abs() < 4.0, "half closed: {}", at(2.3));
    }

    /// The word flies in from the left, stands, and leaves to the right.
    #[test]
    fn the_word_flies_through() {
        let mut app = app(0);
        let mut places = Vec::new();
        for _ in 0..145 {
            app.update();
            let world = app.world_mut();
            let mut texts = world.query_filtered::<&Transform, With<InfoText>>();
            places.push(texts.single(world).map_or(f32::NAN, |tf| tf.translation.x));
        }
        let at = |time: f32| places[(time / STEP).round() as usize - 1];
        assert!(at(0.25) < -30.0, "{}", at(0.25));
        assert_eq!(at(0.6), 0.0);
        assert!(at(2.35) > 50.0, "{}", at(2.35));
    }

    #[test]
    fn the_last_word_depends_on_the_failures() {
        let mut rng = 0;
        let mut picks = |fails, first| -> Vec<usize> {
            let mut all: Vec<usize> = (0..200).map(|_| pick_go(fails, first, &mut rng)).collect();
            all.sort();
            all.dedup();
            all
        };
        assert_eq!(picks(0, true), [0]);
        assert_eq!(picks(0, false), [0, 1, 2]);
        assert_eq!(picks(1, false), [0, 1, 2, 3, 4]);
        assert_eq!(picks(2, false), [3, 4]);
    }
}
