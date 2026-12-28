//! The way into Hell (`HeroLevelEnterPortal`, `HellEndPortal`): the portal of
//! `exit_portal.rs` throws the hero out and closes.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::exit_portal::{Clip, DEPTH, GLOW, Look, PortalArt, curved, rumble};
use crate::sky_portal::{Bolt, SkyPortalArt, within};
use crate::vehicles::Engine;
use crate::vfx::next_unit;
use crate::weather::{Sky, Weather};

/// `enterCounter` and `disappearingCounter`.
const OPEN_TIME: f32 = 2.2;
const CLOSE_TIME: f32 = 2.2;
/// `lightning`: the reach of its places, the sizes, and the life of its particles.
const BOLTS_REACH: f32 = 33.15;
const BOLT_SIZE: std::ops::Range<f32> = 40.0..65.0;
const BOLT_LIFE: f32 = 0.25;
const BOLT_COLOUR: Color = Color::srgb(0.808, 0.961, 1.0);
/// `MinLightningInterval` and `MaxLightningInterval`.
const BOLT_PAUSE: std::ops::Range<f32> = 0.5..3.0;
/// `debris`: the time between two of them, the reach of their places, and how they fly.
const CRUMB_TIME: f32 = 1.0 / 50.0;
const CRUMBS_REACH: f32 = 51.42;
const CRUMB_LIFE: std::ops::Range<f32> = 0.2..0.5;
const CRUMB_SIZE: std::ops::Range<f32> = 2.0..3.5;
const CRUMB_SPEED: f32 = 300.0;
/// Another force in every frame.
const CRUMB_FORCE: [std::ops::Range<f32>; 2] = [-500.0..500.0, 300.0..1000.0];
/// How much longer than wide it is.
const CRUMB_LENGTH: f32 = 7.0;
const CRUMB_DARK: Vec3 = Vec3::new(0.004, 0.016, 0.071);
const CRUMB_BRIGHT: Vec3 = Vec3::new(0.102, 0.627, 1.0);

#[derive(Component)]
#[require(Transform, Visibility, Engine = rumble(0.7, 150.0, 400.0))]
pub struct EnterPortal {
    pub fx_spawned: bool,
    age: f32,
    /// The sky of the level.
    sky: Option<Sky>,
    /// `zapTicker`.
    zap: f32,
    white: f32,
    /// The time up to the next crumb.
    crumb: f32,
}

/// A particle of `debris`.
#[derive(Component)]
pub struct Crumb {
    age: f32,
    life: f32,
    size: f32,
    vel: Vec2,
}

impl EnterPortal {
    pub fn at(place: Vec2) -> (Self, Transform) {
        let portal = Self {
            fx_spawned: false,
            age: 0.0,
            sky: None,
            zap: 0.0,
            white: 1.0,
            crumb: 0.0,
        };
        (portal, Transform::from_translation(place.extend(DEPTH)))
    }

    pub fn is_gone(&self) -> bool {
        self.age >= OPEN_TIME + CLOSE_TIME
    }

    /// `HeroLevelEnterPortal.Update`. True when the hero comes out.
    pub fn run(
        &mut self,
        dt: f32,
        weather: Option<&mut Weather>,
        sfx: &mut Option<ResMut<Messages<Sfx>>>,
    ) -> bool {
        let was_open = self.is_open();
        self.age += dt;
        let closes = was_open && !self.is_open();
        if let Some(weather) = weather {
            if self.sky.is_none() {
                self.sky = weather.sky;
                weather.switch(Sky::Night);
            }
            if closes && let Some(sky) = self.sky {
                weather.switch(sky);
            }
        }
        if closes {
            emit_sfx(sfx, Sfx::EnterPortalClose);
        }
        closes
    }

    fn is_open(&self) -> bool {
        self.age < OPEN_TIME
    }

    pub fn look(&self) -> Look {
        let clip = if self.is_open() {
            Clip::Appears(self.age)
        } else {
            Clip::Disappears(self.age - OPEN_TIME)
        };
        Look {
            clip,
            age: self.age,
            white: self.white,
        }
    }
}

/// The lightnings, the crumbs, and the voice.
#[allow(clippy::too_many_arguments)]
pub fn draw_enter_portal(
    mut commands: Commands,
    time: Res<Time>,
    art: Option<Res<PortalArt>>,
    sky: Option<Res<SkyPortalArt>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut portals: Query<(Entity, &mut EnterPortal, &mut Engine)>,
    bolts: Query<(Entity, &ChildOf), With<Bolt>>,
    mut crumbs: Query<(Entity, &mut Crumb, &mut Sprite, &mut Transform)>,
    mut seed: Local<u32>,
) {
    let dt = time.delta_secs();
    let seed = &mut *seed;
    for (entity, mut crumb, mut sprite, mut tf) in &mut crumbs {
        crumb.age += dt;
        if crumb.age >= crumb.life {
            commands.entity(entity).try_despawn();
        }
        let force = CRUMB_FORCE.map(|range| within(range, seed));
        crumb.vel += Vec2::from(force) * dt;
        tf.translation += (crumb.vel * dt).extend(0.0);
        (*sprite, *tf) = crumb.show(sprite.image.clone(), sprite.color, tf.translation);
    }
    for (entity, mut portal, mut engine) in &mut portals {
        if !portal.is_open() {
            engine.volume -= engine.volume * (8.0 * dt).min(1.0);
            let own = bolts.iter().filter(|(_, parent)| parent.parent() == entity);
            own.for_each(|(bolt, _)| commands.entity(bolt).try_despawn());
            continue;
        }
        portal.white += (1.0 - portal.white) * (12.0 * dt).min(1.0);
        portal.zap -= dt;
        if portal.zap <= 0.0 {
            portal.zap = within(BOLT_PAUSE, seed);
            portal.white = 0.05;
            emit_sfx(&mut sfx, Sfx::EnterPortalZap);
            let image = sky.as_deref().map(SkyPortalArt::bolts).unwrap_or_default();
            let (bolt, mut sprite) = Bolt::strike(image, BOLT_LIFE, within(BOLT_SIZE, seed), seed);
            sprite.color = BOLT_COLOUR;
            let turn = Quat::from_rotation_z(within(0.0..std::f32::consts::FRAC_PI_2, seed));
            let tf = Transform::from_translation(anywhere(BOLTS_REACH, seed).extend(0.06));
            let bolt = (bolt, sprite, tf.with_rotation(turn));
            commands.entity(entity).with_child(bolt);
        }
        portal.crumb -= dt;
        while portal.crumb <= 0.0 {
            portal.crumb += CRUMB_TIME;
            let image = art.as_deref().map(|art| art.crumb.clone());
            let (crumb, place) = Crumb::new(seed);
            let colour = CRUMB_DARK.lerp(CRUMB_BRIGHT, next_unit(seed));
            let colour = Color::srgb_from_array(colour.to_array());
            let (sprite, tf) = crumb.show(image.unwrap_or_default(), colour, place);
            commands.entity(entity).with_child((crumb, sprite, tf));
        }
    }
}

/// A place in a circle.
fn anywhere(reach: f32, seed: &mut u32) -> Vec2 {
    let turn = Vec2::from_angle(next_unit(seed) * std::f32::consts::TAU);
    turn * reach * next_unit(seed).sqrt()
}

impl Crumb {
    fn new(seed: &mut u32) -> (Self, Vec3) {
        // Its way in the depth does not show.
        let depth = next_unit(seed) * 2.0 - 1.0;
        let way = anywhere(1.0, seed).normalize_or(Vec2::X) * (1.0 - depth * depth).sqrt();
        let crumb = Self {
            age: 0.0,
            life: within(CRUMB_LIFE, seed),
            size: within(CRUMB_SIZE, seed),
            vel: way * CRUMB_SPEED,
        };
        (crumb, anywhere(CRUMBS_REACH, seed).extend(GLOW + 0.03))
    }

    fn show(&self, image: Handle<Image>, color: Color, place: Vec3) -> (Sprite, Transform) {
        const SIZES: [(f32, f32, f32); 3] =
            [(0.0, 0.0, 10.299), (0.245, 1.0, 0.0), (1.0, 0.0, -2.05)];
        let width = self.size * curved(&SIZES, self.age / self.life);
        let sprite = Sprite {
            image,
            color,
            custom_size: Some(Vec2::new(width * CRUMB_LENGTH, width)),
            ..default()
        };
        let turn = Quat::from_rotation_z(self.vel.to_angle());
        (
            sprite,
            Transform::from_translation(place).with_rotation(turn),
        )
    }
}
