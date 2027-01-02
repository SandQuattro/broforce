//! `HellPortal`: the gate to Hell opens in America each time the map does.

use bevy::audio::PlaybackMode;
use bevy::core_pipeline::core_2d::{main_opaque_pass_2d, main_transparent_pass_2d};
use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::core_pipeline::{Core2d, Core2dSystems};
use bevy::ecs::schedule::{ScheduleConfigs, ScheduleLabel};
use bevy::ecs::system::BoxedSystem;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::shader::ShaderRef;

use super::art::Art;
use super::helicopter::Watcher;
use super::panel::curve;
use super::particles::{Cloud, sources, spawn_cloud};
use super::{OnMap, Speaker, any_direction, thing};
use crate::assets::world_map::{CHARGE, Emitter, FLASH, ORBS, PORTAL, SPECKS};
use crate::flow::LONGEST_STEP;

/// When the portal bursts open, and when its clip `hellAppear` ends.
const BURST: f32 = 4.0;
const END: f32 = 5.0;
/// The events `PlayElectricity`.
const ZAPS: [f32; 12] = [
    0.0, 1.0, 2.4333, 2.9833, 3.1833, 3.3333, 3.4167, 3.5167, 3.6333, 3.7167, 3.8167, 3.9167,
];
/// The clouds with the times when they begin and the order in which they are
/// drawn.
const CLOUDS: [(&Emitter, f32, f32); 4] = [
    (&CHARGE, 0.0, 40.0),
    (&FLASH, 0.0, 40.0),
    (&ORBS, 3.0, 60.0),
    (&SPECKS, 3.5, 60.0),
];
/// `ShakeIntensity`.
const JOLT: f32 = 1.0;
const AMBIENT_VOLUME: f32 = 0.696;
/// The clip `pulsingScale` of the background: the times and the scales.
const PULSE: [(f32, f32); 10] = [
    (0.0, 0.619),
    (0.15, 0.6231),
    (0.4167, 0.5943),
    (0.75, 0.6159),
    (0.9333, 0.6),
    (3.0, 0.619),
    (3.3667, 0.6005),
    (4.0667, 0.6185),
    (4.6667, 0.5876),
    (6.4833, 0.619),
];
/// Half the width of the quad that bends the picture.
const SWIRL: f32 = 3.1705 / 2.0;

#[derive(Component)]
pub struct Portal {
    age: f32,
    seed: u32,
}

/// A part of the portal with its name.
#[derive(Component)]
pub struct Piece(pub &'static str);

/// The place of a part in the portal.
fn place_of(name: &str) -> Transform {
    let part = PORTAL.parts.iter().find(|part| part.0 == name);
    part.map_or_else(Transform::default, |&(_, place, turn)| {
        Transform::from_translation(place.into()).with_rotation(Quat::from_array(turn))
    })
}

pub fn spawn_portal(commands: &mut Commands, art: &mut Art, seed: u32) {
    let portal = Transform {
        translation: PORTAL.place.into(),
        rotation: Quat::from_array(PORTAL.turn),
        scale: Vec3::splat(PORTAL.scale),
    };
    let portal = (
        OnMap,
        Portal { age: 0.0, seed },
        Visibility::default(),
        portal,
    );
    commands.spawn(portal).with_children(|parts| {
        for name in ["tendrils", "background", "ring", "glow", "pentagram"] {
            let look = format!("portal_{name}");
            let look = thing(art.mesh(&look), art.material(&look));
            parts.spawn((Piece(name), look, Visibility::Hidden, place_of(name)));
        }
    });
}

/// The scale of a part in the clip `hellAppear`.
fn scale(part: &str, age: f32) -> f32 {
    let grow = |from: f32, to: f32, start, end| curve(age - from, to - from, start, end);
    match part {
        "tendrils" => grow(BURST, 4.2833, (0.0, 0.0), (0.901, 3.18)),
        "background" if age >= 4.65 => pulse(age),
        "ring" if age < 4.0833 => grow(BURST, 4.0833, (0.0, 22.74), (0.7, 0.0)),
        "ring" => grow(4.0833, 4.55, (0.7, 0.0), (0.0, 0.0)),
        "glow" => grow(4.2167, 4.4167, (0.0, 1.1784), (0.5628, 0.0)),
        "pentagram" => grow(4.3167, 4.4667, (0.0, 1.1145), (0.2967, 0.0)),
        _ => 0.0,
    }
}

fn pulse(age: f32) -> f32 {
    let age = age % PULSE[PULSE.len() - 1].0;
    let next = PULSE.partition_point(|key| key.0 <= age);
    let [from, to] = [PULSE[next - 1], PULSE[next]];
    curve(age - from.0, to.0 - from.0, (from.1, 0.0), (to.1, 0.0))
}

#[allow(clippy::too_many_arguments)]
pub fn open_portal(
    time: Res<Time>,
    mut commands: Commands,
    mut art: Art,
    mut speaker: Speaker,
    mut watcher: Single<&mut Watcher>,
    portal: Single<(&mut Portal, &Transform)>,
    mut pieces: Query<(&Piece, &mut Transform, &mut Visibility), Without<Portal>>,
) {
    let (mut portal, place) = portal.into_inner();
    let before = portal.age;
    portal.age += time.delta_secs().min(LONGEST_STEP);
    let age = portal.age;
    let passes = |moment: f32| (before..age).contains(&moment);
    for (kind, begins, order) in CLOUDS {
        if !passes(begins) {
            continue;
        }
        for source in sources(kind, place.with_scale(Vec3::ONE)) {
            let mut cloud = Cloud::new(kind, source);
            cloud.order = order;
            spawn_cloud(&mut commands, &mut art, cloud);
        }
    }
    if ZAPS.into_iter().any(passes) {
        // The crackle becomes louder and higher.
        let rise = move |from, to| curve(age - 2.5, BURST - 2.5, from, to);
        let zap = speaker.one_of("zap", rise((0.5, 0.0), (1.0, 0.567)), &mut portal.seed);
        speaker.change(zap, move |sound| {
            sound.speed = rise((1.0, 0.0), (2.0, 1.44));
        });
    }
    if passes(BURST) {
        speaker.play("portal_opens", 1.0);
        let ambient = speaker.play("portal", AMBIENT_VOLUME);
        speaker.change(ambient, |sound| sound.mode = PlaybackMode::Loop);
        watcher.shake(any_direction(&mut portal.seed), JOLT);
    }
    for (piece, mut place, mut visibility) in &mut pieces {
        let scale = scale(piece.0, age);
        place.scale = Vec3::splat(scale);
        visibility.set_if_neq(match scale > 0.0 {
            true => Visibility::Inherited,
            false => Visibility::Hidden,
        });
    }
}

/// `Custom/PortalDistort`: the picture turns around the middle of the portal.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default, Debug)]
#[extract_app(bevy::render::RenderApp)]
pub struct Swirl {
    /// From the picture (-1 to 1) into the quad, whose edges are at 1.
    pub into_quad: Mat3,
    strength: f32,
    _pad: Vec3,
}

impl FullscreenMaterial for Swirl {
    fn fragment_shader() -> ShaderRef {
        "shaders/portal_swirl.wgsl".into()
    }

    fn schedule() -> impl ScheduleLabel + Clone {
        Core2d
    }

    /// The portal itself is drawn over the bent picture.
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system
            .in_set(Core2dSystems::MainPass)
            .after(main_opaque_pass_2d)
            .before(main_transparent_pass_2d)
    }
}

/// `_DistortStr` in the clip `hellAppear`.
fn strength(age: f32) -> f32 {
    let half = (END - BURST) / 2.0;
    match age - BURST {
        age if age < half => curve(age, half, (5.0, 0.0), (-5.0, 0.0)),
        age => curve(age - half, half, (-5.0, 0.0), (0.0, 0.0)),
    }
}

/// `SetDistortValue`.
pub fn bend_picture(
    mut commands: Commands,
    portal: Single<(&Portal, &Transform)>,
    eye: Single<(Entity, &Transform, &Projection), With<Watcher>>,
) {
    let (portal, place) = *portal;
    let (eye, view, lens) = *eye;
    if !(BURST..END).contains(&portal.age) {
        commands.entity(eye).remove::<Swirl>();
        return;
    }
    let quad = place.mul_transform(place_of("swirl").with_scale(Vec3::splat(SWIRL)));
    let clip = lens.get_clip_from_view() * view.to_matrix().inverse() * quad.to_matrix();
    // The quad lies in its plane z = 0, and the depth is of no interest.
    let [x, y, middle] = [clip.x_axis, clip.y_axis, clip.w_axis].map(|v| v.xyw());
    commands.entity(eye).insert(Swirl {
        into_quad: Mat3::from_cols(x, y, middle).inverse(),
        strength: strength(portal.age),
        _pad: Vec3::ZERO,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_the_portal_grow_one_after_another() {
        let parts = ["tendrils", "background", "ring", "glow", "pentagram"];
        let scales = |age: f32| parts.map(|part| scale(part, age));
        assert_eq!(scales(3.9), [0.0; 5]);
        let close = |age: f32, expected: [f32; 5]| {
            for ((is, wanted), part) in scales(age).into_iter().zip(expected).zip(parts) {
                assert!((is - wanted).abs() < 2e-3, "{part} at {age}: {is}");
            }
        };
        close(4.0833, [0.1329, 0.0, 0.7, 0.0, 0.0]);
        close(4.3167, [0.901, 0.0, 0.35, 0.3105, 0.0]);
        close(4.6, [0.901, 0.0, 0.0, 0.5628, 0.2967]);
        // The background pulses from the beginning, and is seen later.
        close(4.6667, [0.901, 0.5876, 0.0, 0.5628, 0.2967]);
        close(6.4833 + 0.4167, [0.901, 0.5943, 0.0, 0.5628, 0.2967]);
        close(6.4833 * 3.0 + 1.9667, [0.901, 0.6095, 0.0, 0.5628, 0.2967]);
    }

    #[test]
    fn the_picture_turns_one_way_and_then_the_other() {
        let strengths = [4.0, 4.25, 4.5, 4.75, 5.0].map(strength);
        for (is, wanted) in strengths.into_iter().zip([5.0, 0.0, -5.0, -2.5, 0.0]) {
            assert!((is - wanted).abs() < 1e-3, "{strengths:?}");
        }
    }
}
