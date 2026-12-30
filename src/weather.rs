//! `WeatherController` and `ColorShiftController`: the sky, the rain, the
//! colours, the glow, and the flashes of a level, and their changes.

use bevy::prelude::*;

use crate::cutscene::CutsceneState;
use crate::glow::Glow;
use crate::grade::{Grade, Lut};
use crate::hanging::chance;
use crate::layers::WorldCamera;
use crate::level::{BiomeTheme, Doodad, LevelData, LevelMeta, PORTAL, TriggerActionDef};
use crate::parallax::ParallaxCamera;
use crate::vfx::VfxEvent;

/// A change of the sky, of its colours, and of the light.
pub const SKY_SECONDS: f32 = 0.8;
/// A change of the rain.
const RAIN_SECONDS: f32 = 2.0;
/// `LightingOverlay` of a night in Hell, `nightColorHell`.
const HELL_NIGHT: Vec3 = Vec3::new(212.0 / 255.0, 172.0 / 255.0, 0.6);
/// `bloomThreshhold` of the camera before the first change.
const FIRST_THRESHOLD: f32 = 0.4;
/// `minRange` and `maxRange` of a hot flash.
const HOT_NEAR: f32 = 100.0;
const HOT_FAR: f32 = 256.0;
/// The shortest time between two lightnings, if they are no pair.
const STRIKE_SECONDS: f32 = 2.0;
/// `LightningObject.Flash`.
const LIT_SECONDS: f32 = 1.0 / 14.0;

/// `WeatherType` without the values that change nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sky {
    Day,
    Night,
    Burning,
    Overcast,
    DampCave,
}

impl Sky {
    pub fn from_raw(weather: u8) -> Option<Self> {
        match weather {
            2 => Some(Self::Day),
            3 => Some(Self::Night),
            4 => Some(Self::Burning),
            6 => Some(Self::Overcast),
            7 => Some(Self::DampCave),
            _ => None,
        }
    }

    /// `WeatherController.CheckInitialWeather`; `None` is the ordinary look.
    pub fn at_start(theme: BiomeTheme, weather: u8) -> Option<Self> {
        Self::from_raw(weather).or(match theme {
            BiomeTheme::Hell | BiomeTheme::Forest => Some(Self::Day),
            BiomeTheme::BurningJungle => Some(Self::Burning),
            // A city would have a rainy night, but every one names its weather.
            BiomeTheme::Jungle | BiomeTheme::City | BiomeTheme::America | BiomeTheme::Desert => {
                None
            }
        })
    }

    /// The other skies that the events of a level bring.
    pub fn later(level: &LevelData) -> Vec<Self> {
        let theme = level.biome_theme();
        let first = Self::at_start(theme, level.meta.weather);
        let actions = level.triggers.iter().flat_map(|t| &t.actions);
        let events = actions.filter_map(|action| match *action {
            TriggerActionDef::Weather { weather, .. } => Self::from_raw(weather),
            _ => None,
        });
        let has = |satan: fn(&Doodad) -> bool| level.doodads.iter().any(satan);
        // `FinishStage2Transformation` of Satan.
        let fire = has(|d| (d.dtype, d.variation) == (73, 0)).then_some(Self::Burning);
        // `HeroLevelExitPortal.Start`, at the checkpoint of an ordinary Satan, and
        // `HeroLevelEnterPortal.Update`.
        let exit = theme == BiomeTheme::Hell && has(|d| d.dtype == 4);
        let night = (exit || level.meta.spawn_mode == PORTAL).then_some(Self::Night);
        let mut skies = vec![];
        for sky in events.chain(fire).chain(night) {
            if first != Some(sky) && !skies.contains(&sky) {
                skies.push(sky);
            }
        }
        skies
    }

    /// `LightningFlashController.Start`.
    pub fn storms(theme: BiomeTheme, first: Option<Self>) -> bool {
        theme == BiomeTheme::Forest && first == Some(Self::Night)
    }

    /// Directory of the backdrops under this sky.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Night => "night",
            Self::Burning => "burning",
            Self::Overcast => "overcast",
            Self::DampCave => "damp_cave",
        }
    }

    /// `targetBloomIntensity` and `targetBloomThreshold`.
    fn glow(sky: Option<Self>) -> (f32, f32) {
        match sky {
            Some(Self::Night) => (2.0, 0.2),
            Some(Self::Overcast) => (1.0, 0.32),
            Some(Self::DampCave) => (1.0, 0.38),
            _ => (1.0, 0.4),
        }
    }
}

/// `RainType` without `NoChange`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rain {
    Dry,
    Drizzle,
    Pouring,
}

impl Rain {
    fn from_raw(rain: u8) -> Option<Self> {
        match rain {
            0 | 4 => Some(Self::Dry),
            2 => Some(Self::Pouring),
            3 => Some(Self::Drizzle),
            _ => None,
        }
    }

    fn amount(self) -> f32 {
        match self {
            Self::Dry => 0.0,
            Self::Drizzle => 0.15,
            Self::Pouring => 1.0,
        }
    }
}

/// `ColorShiftController.SwitchWeather`.
fn table_of(theme: BiomeTheme, sky: Sky) -> Lut {
    match (theme, sky) {
        (BiomeTheme::BurningJungle, Sky::Burning) => Lut::BurningJungle,
        (BiomeTheme::City, Sky::Burning) => Lut::BurningCity,
        (BiomeTheme::City, Sky::DampCave) => Lut::DampCaveCity,
        (BiomeTheme::City | BiomeTheme::Jungle | BiomeTheme::BurningJungle, Sky::Night) => {
            Lut::CityNight
        }
        (BiomeTheme::Jungle | BiomeTheme::Forest, Sky::DampCave) => Lut::DampCave,
        (BiomeTheme::Forest, Sky::Day) => Lut::Chernobyl,
        (BiomeTheme::Forest, Sky::Burning) => Lut::Factory,
        (BiomeTheme::Forest, Sky::Night) => Lut::ForestNight,
        (BiomeTheme::Hell, Sky::Day) => Lut::HellDay,
        (BiomeTheme::Hell, Sky::Burning) => Lut::HellBurning,
        (BiomeTheme::Hell, Sky::Night) => Lut::HellNight,
        (BiomeTheme::Jungle | BiomeTheme::Forest | BiomeTheme::Hell, Sky::Overcast) => Lut::Rainy,
        // No level has the others.
        _ => Lut::Blank,
    }
}

/// The background sounds of `Sound` that the levels use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ambience {
    Jungle,
    City,
    BurningJungle,
    AlienCave,
    Hell,
    HellFire,
    Rain,
    HeavyRain,
    Desert,
}

impl Ambience {
    /// `Sound.SwitchAmbienceTo`: `None` changes nothing, `Some(None)` is silence.
    fn from_raw(ambience: u8) -> Option<Option<Self>> {
        Some(match ambience {
            1 => None,
            3 => Some(Self::Jungle),
            4 => Some(Self::City),
            5 => Some(Self::BurningJungle),
            7 => Some(Self::AlienCave),
            8 => Some(Self::Hell),
            9 => Some(Self::Rain),
            10 => Some(Self::HeavyRain),
            11 => Some(Self::HellFire),
            12 => Some(Self::Desert),
            _ => return None,
        })
    }

    pub fn is_rain(self) -> bool {
        matches!(self, Self::Rain | Self::HeavyRain)
    }

    /// `Sound.PlayAutomaticAmbient`. It never rains in a Hell that dries up.
    fn of(theme: BiomeTheme) -> Option<Self> {
        match theme {
            BiomeTheme::Jungle | BiomeTheme::Forest => Some(Self::Jungle),
            BiomeTheme::City | BiomeTheme::America => Some(Self::City),
            BiomeTheme::BurningJungle => Some(Self::BurningJungle),
            BiomeTheme::Desert => Some(Self::Desert),
            BiomeTheme::Hell => None,
        }
    }
}

/// A value on its way from one to another.
#[derive(Clone, Copy, Debug)]
struct Shift<T> {
    from: T,
    to: T,
}

impl Shift<f32> {
    fn at(self, done: f32) -> f32 {
        self.from.lerp(self.to, done)
    }
}

/// `FullScreenFlashEffect`: the whole picture in other colours for a moment.
#[derive(Clone, Copy, Debug)]
struct Flash {
    table: Lut,
    strength: f32,
    /// `fadeTime`: seconds for a strength of 1.
    seconds: f32,
}

/// `LightningFlashController`.
#[derive(Clone, Copy, Default, Debug)]
struct Storm {
    /// `lightningCounter`: a lightning strikes beyond [`STRIKE_SECONDS`].
    counter: f32,
    strikes: u16,
}

#[derive(Resource, Debug)]
pub struct Weather {
    pub theme: BiomeTheme,
    pub sky: Option<Sky>,
    table: Shift<Lut>,
    light: Shift<f32>,
    /// Seconds since the last change of the sky.
    sky_age: f32,
    rain: Rain,
    rain_amount: Shift<f32>,
    rain_age: f32,
    /// `None` while the level has no glow.
    pub glow: Option<Glow>,
    /// `bloomEffectM` and `bloomThresholdM`.
    glow_share: (f32, f32),
    flash: Option<Flash>,
    /// `ColorShiftController.slowTimeEffectCounter` and current blend for `Preset_TimeSlow`.
    slow_elapsed: f32,
    slow_blend: f32,
    pub ambience: Option<Ambience>,
    storm: Option<Storm>,
    /// Seconds that the clouds are lit by a lightning.
    lit: f32,
}

impl Weather {
    /// The weather at the start of a level.
    pub fn new(theme: BiomeTheme, meta: &LevelMeta) -> Self {
        let sky = Sky::at_start(theme, meta.weather);
        let table = sky.map_or(Lut::Blank, |sky| table_of(theme, sky));
        let still = |value| Shift {
            from: value,
            to: value,
        };
        Self {
            theme,
            sky,
            table: Shift {
                from: table,
                to: table,
            },
            light: still(night_light(theme, sky)),
            sky_age: SKY_SECONDS,
            rain: Rain::Dry,
            rain_amount: still(0.0),
            rain_age: RAIN_SECONDS,
            glow: meta.bloom.map(|(intensity, _)| Glow {
                intensity,
                threshold: FIRST_THRESHOLD,
            }),
            glow_share: meta.bloom.unwrap_or((1.0, 1.0)),
            flash: None,
            slow_elapsed: 0.0,
            slow_blend: 0.0,
            ambience: Ambience::from_raw(meta.ambience).flatten(),
            storm: Sky::storms(theme, sky).then(Storm::default),
            lit: 0.0,
        }
    }

    /// `WeatherAction` with the numbers of the level file.
    pub fn change(&mut self, sky: u8, rain: u8, ambience: u8) {
        if let Some(rain) = Rain::from_raw(rain) {
            self.switch_rain(rain);
        }
        if let Some(sky) = Sky::from_raw(sky) {
            self.switch(sky);
        }
        // Drizzle and rain bring their own sound.
        if let Some(ambience) = Ambience::from_raw(ambience)
            && !matches!(rain, 2 | 3)
        {
            self.ambience = ambience;
        }
    }

    /// `WeatherController.SwitchWeather`.
    pub fn switch(&mut self, sky: Sky) {
        if self.sky == Some(sky) {
            return;
        }
        self.light = Shift {
            from: self.light.at(self.sky_done()),
            to: night_light(self.theme, Some(sky)),
        };
        self.table = Shift {
            from: self.table.to,
            to: table_of(self.theme, sky),
        };
        self.sky = Some(sky);
        self.sky_age = 0.0;
        self.move_rain(self.rain);
    }

    fn switch_rain(&mut self, rain: Rain) {
        if self.rain == rain {
            return;
        }
        self.move_rain(rain);
        self.rain = rain;
        match rain {
            Rain::Drizzle => self.ambience = Some(Ambience::Rain),
            Rain::Pouring => self.ambience = Some(Ambience::HeavyRain),
            Rain::Dry if self.ambience.is_some_and(Ambience::is_rain) => {
                self.ambience = Ambience::of(self.theme);
            }
            Rain::Dry => {}
        }
    }

    fn move_rain(&mut self, rain: Rain) {
        self.rain_amount = Shift {
            from: self.rain_amount(),
            to: rain.amount(),
        };
        self.rain_age = 0.0;
    }

    /// `ColorShiftController.SetBloomEffectIntensity`.
    pub fn set_glow(&mut self, intensity: f32, threshold: f32) {
        self.glow_share = (intensity, threshold);
        self.glow.get_or_insert(Glow {
            intensity: 0.0,
            threshold: FIRST_THRESHOLD,
        });
    }

    /// `FullScreenFlashEffect.FlashHot`, `away` from the middle of the picture.
    fn flash_hot(&mut self, strength: f32, away: Vec2) {
        let beyond = (away.abs().max_element() - HOT_NEAR).max(0.0);
        let strength = strength * (1.0 - beyond / (HOT_FAR - HOT_NEAR));
        if strength > 0.0 {
            self.flash = Some(Flash {
                table: Lut::Hot,
                strength,
                seconds: 0.2,
            });
        }
    }

    /// `FullScreenFlashEffect.FlashLightning`.
    fn flash_lightning(&mut self, strength: f32) {
        self.flash = Some(Flash {
            table: Lut::Lightning,
            strength,
            seconds: 0.1,
        });
    }

    pub fn advance(&mut self, dt: f32) {
        self.sky_age += dt;
        let burning = self.sky == Some(Sky::Burning);
        self.rain_age += dt * if burning { 4.0 } else { 1.0 };
        if let Some(glow) = &mut self.glow {
            let (intensity, threshold) = Sky::glow(self.sky);
            let share = self.glow_share;
            glow.intensity = step(glow.intensity, intensity * share.0, dt);
            glow.threshold = step(glow.threshold, threshold * share.1, dt * 0.2);
        }
        if let Some(flash) = &mut self.flash {
            flash.strength -= dt / flash.seconds;
            if flash.strength <= 0.0 {
                self.flash = None;
            }
        }
    }

    /// `LightningFlashController.Update`: whether a lightning strikes now.
    pub fn lightning(&mut self, dt: f32) -> bool {
        self.lit -= dt;
        let Some(storm) = &mut self.storm else {
            return false;
        };
        storm.counter += dt;
        if storm.counter <= STRIKE_SECONDS {
            return false;
        }
        storm.strikes = storm.strikes.wrapping_add(1);
        let seed = f32::from(storm.strikes) + storm.counter;
        storm.counter -= match chance(seed + 0.5) {
            // Two in a row.
            luck if luck < 0.2 => 0.4 + chance(seed),
            _ => 2.0 + chance(seed) * 6.0,
        };
        self.lit = LIT_SECONDS;
        true
    }

    pub fn lit(&self) -> bool {
        self.lit > 0.0
    }

    fn sky_done(&self) -> f32 {
        (self.sky_age / SKY_SECONDS).min(1.0)
    }

    /// Share of the rain that `RainType.Raining` brings.
    pub fn rain_amount(&self) -> f32 {
        self.rain_amount.at((self.rain_age / RAIN_SECONDS).min(1.0))
    }

    /// The colours of the world, `None` if they are the ordinary ones.
    pub(crate) fn world_look(&self) -> Option<Grade> {
        let Shift { from, to } = self.table;
        let done = self.sky_done();
        let light = Vec3::ONE.lerp(HELL_NIGHT, self.light.at(done));
        let ordinary = to == Lut::Blank && (from == Lut::Blank || done == 1.0);
        (!ordinary || light != Vec3::ONE).then(|| Grade::of_layer(from, to, done, light))
    }

    /// `ColorShiftController.Update` (`slowTimeEffectTime` / `timeSlowColorMap`).
    pub fn step_time_slow(&mut self, remaining: f32, dt: f32) {
        if remaining > 0.0 {
            self.slow_elapsed += dt;
            let fade_in = (self.slow_elapsed * 8.0).clamp(0.0, 1.0);
            let fade_out = 1.0 - (remaining * 4.0).clamp(0.0, 1.0);
            self.slow_blend = (fade_in - fade_out).clamp(0.0, 1.0);
            self.flash = None;
        } else {
            self.slow_elapsed = 0.0;
            self.slow_blend = 0.0;
        }
    }

    /// The colours of the whole picture during slow-mo or a flash.
    fn flash_look(&self) -> Option<Grade> {
        if self.slow_blend > 0.0 {
            return Some(Grade::of_picture(Lut::TimeSlow, self.slow_blend));
        }
        let flash = self.flash?;
        Some(Grade::of_picture(flash.table, flash.strength.min(1.0)))
    }
}

/// `targetLightingIntensity`; the light of the other nights is white or of no
/// level.
fn night_light(theme: BiomeTheme, sky: Option<Sky>) -> f32 {
    match (theme, sky) {
        (BiomeTheme::Hell, Some(Sky::Night)) => 1.0,
        _ => 0.0,
    }
}

/// `value` nearer to `goal` by at most `by`.
fn step(value: f32, goal: f32, by: f32) -> f32 {
    value + (goal - value).clamp(-by, by)
}

/// `WeatherController.Update`, `ColorShiftController.Update`, and
/// `FullScreenFlashEffect.LateUpdate`.
#[allow(clippy::too_many_arguments)]
pub fn update_weather(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Res<CutsceneState>,
    time_slow: Option<Res<crate::player::TimeSlow>>,
    mut weather: ResMut<Weather>,
    mut effects: MessageReader<VfxEvent>,
    world_q: Query<Entity, With<WorldCamera>>,
    front_q: Query<(Entity, &Transform), With<ParallaxCamera>>,
) {
    let (Ok(world), Ok((front, view))) = (world_q.single(), front_q.single()) else {
        return;
    };
    let slow_remaining = time_slow.as_deref().map_or(0.0, |ts| ts.timer);
    for effect in effects.read() {
        match *effect {
            _ if cutscene.active => {}
            VfxEvent::HotFlash { pos, strength } if slow_remaining <= 0.0 => {
                weather.flash_hot(strength, pos - view.translation.truncate());
            }
            VfxEvent::Lightning { strength } => weather.flash_lightning(strength),
            _ => {}
        }
    }
    if weather.lightning(time.delta_secs()) && !cutscene.active {
        weather.flash_lightning(1.0);
    }
    weather.advance(time.delta_secs());
    weather.step_time_slow(slow_remaining, time.delta_secs());
    show(&mut commands.entity(world), weather.world_look());
    let mut front = commands.entity(front);
    show(&mut front, weather.flash_look());
    show(&mut front, weather.glow.filter(|glow| glow.intensity > 0.0));
}

/// Puts the look on the camera, or takes it away.
fn show<T: Component>(camera: &mut EntityCommands, look: Option<T>) {
    match look {
        Some(look) => camera.insert(look),
        None => camera.remove::<T>(),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weather(theme: BiomeTheme, weather: u8, bloom: Option<(f32, f32)>) -> Weather {
        let meta = LevelMeta {
            weather,
            ambience: 1,
            bloom,
            ..default()
        };
        Weather::new(theme, &meta)
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn every_level_starts_under_its_sky() {
        use BiomeTheme::*;
        for (theme, raw, table) in [
            (Jungle, 1, None),
            (Jungle, 7, Some(Lut::DampCave)),
            (City, 2, None),
            (City, 3, Some(Lut::CityNight)),
            (City, 4, Some(Lut::BurningCity)),
            (City, 7, Some(Lut::DampCaveCity)),
            (BurningJungle, 1, Some(Lut::BurningJungle)),
            (Forest, 2, Some(Lut::Chernobyl)),
            (Forest, 3, Some(Lut::ForestNight)),
            (Forest, 4, Some(Lut::Factory)),
            (Forest, 6, Some(Lut::Rainy)),
            (Forest, 7, Some(Lut::DampCave)),
            (Hell, 1, Some(Lut::HellDay)),
            (Hell, 4, Some(Lut::HellBurning)),
            (Hell, 6, Some(Lut::Rainy)),
        ] {
            let look = weather(theme, raw, None).world_look();
            let wanted = table.map(|table| Grade::of_layer(table, table, 1.0, Vec3::ONE));
            assert_eq!(look, wanted, "{theme:?} {raw}");
        }
    }

    /// The second form of Satan sets the sky on fire, and the portals of Hell bring
    /// the night.
    #[test]
    fn a_level_knows_the_skies_that_its_satan_and_its_portal_bring() {
        let missions = crate::level::CAMPAIGN_MISSIONS;
        let root = crate::assets::local_assets_dir();
        for (id, sky) in [
            ("level_beefysatan", Sky::Burning),
            ("level_beefysatan", Sky::Night),
            ("level_hell_portal", Sky::Night),
        ] {
            let place = missions.iter().position(|m| m.id == id);
            let level = crate::level::load_mission_level(&root, place.unwrap());
            assert!(Sky::later(&level).contains(&sky), "{id}");
        }
    }

    #[test]
    fn the_night_of_the_last_level_falls_in_less_than_a_second() {
        let mut weather = weather(BiomeTheme::Hell, 4, None);
        weather.change(3, 3, 0);
        weather.advance(0.2);
        let look = weather.world_look().unwrap();
        let tables = (Lut::HellBurning as u32, Lut::HellNight as u32);
        assert_eq!((look.from, look.to), tables);
        assert!(close(look.blend, 0.25), "{}", look.blend);
        assert!(
            look.light
                .abs_diff_eq(Vec3::ONE.lerp(HELL_NIGHT, 0.25), 1e-3)
        );
        weather.advance(1.0);
        let look = weather.world_look().unwrap();
        assert_eq!((look.blend, look.light), (1.0, HELL_NIGHT));

        // The same sky again starts nothing.
        weather.change(3, 1, 0);
        assert_eq!(weather.world_look().unwrap().blend, 1.0);
        // The forest has a white light at night.
        let forest = self::weather(BiomeTheme::Forest, 3, None);
        assert_eq!(forest.world_look().unwrap().light, Vec3::ONE);
    }

    #[test]
    fn rain_comes_and_goes_in_two_seconds() {
        let mut weather = weather(BiomeTheme::Forest, 6, None);
        assert_eq!(weather.rain_amount(), 0.0);
        weather.change(1, 2, 0);
        weather.advance(1.0);
        assert!(close(weather.rain_amount(), 0.5));
        weather.advance(1.5);
        assert_eq!(weather.rain_amount(), 1.0);
        weather.change(1, 3, 0);
        weather.advance(2.0);
        assert!(close(weather.rain_amount(), 0.15));
        // `NoChange`.
        weather.change(1, 1, 0);
        weather.advance(2.0);
        assert!(close(weather.rain_amount(), 0.15));
        weather.change(1, 4, 0);
        weather.advance(2.0);
        assert_eq!(weather.rain_amount(), 0.0);

        // Four times as fast in a burning land.
        let mut burning = self::weather(BiomeTheme::BurningJungle, 1, None);
        burning.change(1, 2, 0);
        burning.advance(0.25);
        assert!(close(burning.rain_amount(), 0.5));
    }

    #[test]
    fn rain_brings_its_own_sound() {
        let mut weather = weather(BiomeTheme::Forest, 6, None);
        assert_eq!(weather.ambience, None);
        weather.change(1, 3, 0);
        assert_eq!(weather.ambience, Some(Ambience::Rain));
        weather.change(1, 2, 7);
        assert_eq!(
            weather.ambience,
            Some(Ambience::HeavyRain),
            "not the event's"
        );
        weather.change(1, 4, 0);
        assert_eq!(weather.ambience, Some(Ambience::Jungle));
        weather.change(1, 1, 7);
        assert_eq!(weather.ambience, Some(Ambience::AlienCave));
        weather.change(1, 1, 0);
        assert_eq!(weather.ambience, Some(Ambience::AlienCave));
        // The end of the rain ends only the sound of the rain.
        weather.change(1, 3, 0);
        weather.change(1, 1, 7);
        weather.change(1, 4, 0);
        assert_eq!(weather.ambience, Some(Ambience::AlienCave));
        weather.change(1, 1, 1);
        assert_eq!(weather.ambience, None);

        let meta = LevelMeta {
            weather: 4,
            ambience: 4,
            ..default()
        };
        let fortress = Weather::new(BiomeTheme::City, &meta);
        assert_eq!(fortress.ambience, Some(Ambience::City));
    }

    #[test]
    fn the_glow_follows_the_sky_and_the_event() {
        assert!(weather(BiomeTheme::Jungle, 1, None).glow.is_none());
        let mut weather = weather(BiomeTheme::Forest, 3, Some((0.5, 0.5)));
        let glow = |weather: &Weather| {
            let glow = weather.glow.unwrap();
            (glow.intensity, glow.threshold)
        };
        assert_eq!(glow(&weather), (0.5, 0.4));
        weather.advance(0.25);
        let (intensity, threshold) = glow(&weather);
        assert!(close(intensity, 0.75) && close(threshold, 0.35));
        // The night doubles the glow and halves its threshold.
        for _ in 0..100 {
            weather.advance(0.1);
        }
        let (intensity, threshold) = glow(&weather);
        assert!(close(intensity, 1.0) && close(threshold, 0.1));

        weather.set_glow(0.25, 1.0);
        weather.advance(0.1);
        assert!(close(glow(&weather).0, 0.9));

        // A level without a glow gets it from zero.
        let mut dark = self::weather(BiomeTheme::Jungle, 1, None);
        dark.set_glow(1.0, 1.0);
        dark.advance(0.25);
        assert!(close(glow(&dark).0, 0.25));
    }

    #[test]
    fn a_flash_fades_and_is_weaker_far_away() {
        let mut weather = weather(BiomeTheme::Jungle, 1, None);
        assert!(weather.flash_look().is_none());
        weather.flash_hot(1.0, Vec2::new(90.0, -100.0));
        weather.advance(0.05);
        let look = weather.flash_look().unwrap();
        assert_eq!((look.from, look.to), (Lut::Blank as u32, Lut::Hot as u32));
        assert!(close(look.blend, 0.75), "{}", look.blend);
        weather.advance(0.16);
        assert!(weather.flash_look().is_none());

        weather.flash_hot(1.0, Vec2::new(178.0, 0.0));
        weather.advance(0.0);
        assert!(close(weather.flash_look().unwrap().blend, 0.5));
        weather.advance(1.0);
        weather.flash_hot(1.0, Vec2::new(0.0, -260.0));
        weather.advance(0.0);
        assert!(weather.flash_look().is_none(), "too far away");

        weather.flash_lightning(1.0);
        weather.advance(0.05);
        let look = weather.flash_look().unwrap();
        assert_eq!(look.to, Lut::Lightning as u32);
        assert!(close(look.blend, 0.5));
    }

    #[test]
    fn lightnings_strike_in_a_forest_that_starts_at_night() {
        let mut storm = weather(BiomeTheme::Forest, 3, None);
        let (mut strikes, mut lit) = (vec![], 0);
        for frame in 0..60 * 600 {
            if storm.lightning(1.0 / 60.0) {
                strikes.push(frame as f32 / 60.0);
            }
            lit += storm.lit() as usize;
        }
        assert!((strikes[0] - 2.0).abs() < 0.05, "{}", strikes[0]);
        let gaps: Vec<f32> = strikes.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(gaps.iter().all(|gap| (0.35..8.1).contains(gap)), "{gaps:?}");
        let double = gaps.iter().filter(|gap| **gap < 1.5).count() as f32;
        let share = double / gaps.len() as f32;
        assert!((0.1..0.3).contains(&share), "{share}");
        // `Flash`: 1/14 s.
        let frames = lit as f32 / strikes.len() as f32;
        assert!((4.0..=5.0).contains(&frames), "{frames}");

        for (theme, raw) in [(BiomeTheme::Forest, 2), (BiomeTheme::Hell, 3)] {
            let mut calm = weather(theme, raw, None);
            calm.change(3, 1, 0);
            assert!((0..60).all(|_| !calm.lightning(1.0)), "{theme:?} {raw}");
        }
    }

    fn app(weather: Weather) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<CutsceneState>()
            .add_message::<VfxEvent>()
            .insert_resource(weather)
            .add_systems(Update, update_weather);
        let view = Transform::from_xyz(1000.0, 200.0, 0.0);
        let front = app.world_mut().spawn((ParallaxCamera, view)).id();
        let world = app.world_mut().spawn(WorldCamera).id();
        (app, front, world)
    }

    #[test]
    fn a_lightning_flashes_only_outside_a_cutscene() {
        for cutscene in [false, true] {
            let (mut app, front, _) = app(weather(BiomeTheme::Forest, 3, None));
            app.world_mut().resource_mut::<CutsceneState>().active = cutscene;
            for _ in 0..126 {
                let mut time = app.world_mut().resource_mut::<Time>();
                time.advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
                app.update();
                if app.world().resource::<Weather>().lit() {
                    break;
                }
            }
            assert!(app.world().resource::<Weather>().lit());
            let flash = app.world().get::<Grade>(front);
            assert_eq!(flash.is_some(), !cutscene);
        }
    }

    #[test]
    fn the_cameras_get_the_looks_of_their_layers() {
        let hell = weather(BiomeTheme::Hell, 1, Some((0.5, 1.0)));
        let (mut app, front, world) = app(hell);
        app.update();
        assert!(app.world().get::<Grade>(world).is_some());
        assert!(app.world().get::<Grade>(front).is_none());
        assert_eq!(app.world().get::<Glow>(front).unwrap().intensity, 0.5);
        assert!(app.world().get::<Glow>(world).is_none());

        let hot = VfxEvent::HotFlash {
            pos: Vec2::new(1178.0, 200.0),
            strength: 1.0,
        };
        app.world_mut().write_message(hot);
        app.update();
        let look = Grade::of_picture(Lut::Hot, 0.5);
        assert_eq!(app.world().get::<Grade>(front), Some(&look));
        // No flash behind a card.
        app.insert_resource(weather(BiomeTheme::Jungle, 1, None));
        app.world_mut().resource_mut::<CutsceneState>().active = true;
        app.world_mut()
            .write_message(VfxEvent::Lightning { strength: 1.0 });
        app.update();
        assert!(app.world().get::<Grade>(front).is_none());
        // The jungle has the ordinary colours and no glow.
        assert!(app.world().get::<Grade>(world).is_none());
        assert!(app.world().get::<Glow>(front).is_none());
    }

    #[test]
    fn time_slow_applies_timeslow_lut_and_suppresses_hot_flash() {
        let (mut app, front, _) = app(weather(BiomeTheme::Jungle, 1, None));
        app.insert_resource(crate::player::TimeSlow { timer: 1.5 });
        app.world_mut().write_message(VfxEvent::HotFlash {
            pos: Vec2::new(1000.0, 200.0),
            strength: 1.0,
        });
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.2));
        app.update();
        let look = app
            .world()
            .get::<Grade>(front)
            .expect("TimeSlow must apply Lut::TimeSlow on front camera");
        assert_eq!(look.to, Lut::TimeSlow as u32);
        assert!((look.blend - 1.0).abs() < 1e-3);

        // Near the end of slow-mo (`0.1 s` left), blend fades smoothly to 0.4.
        app.world_mut()
            .resource_mut::<crate::player::TimeSlow>()
            .timer = 0.1;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
        app.update();
        let fading = app.world().get::<Grade>(front).unwrap();
        assert_eq!(fading.to, Lut::TimeSlow as u32);
        assert!(
            fading.blend > 0.3 && fading.blend < 0.5,
            "blend={}",
            fading.blend
        );

        // Once slow-mo ends, the LUT clears.
        app.world_mut()
            .resource_mut::<crate::player::TimeSlow>()
            .timer = 0.0;
        app.update();
        assert!(app.world().get::<Grade>(front).is_none());
    }
}
