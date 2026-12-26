//! Camera effects shared between games.

use bevy::camera::ScalingMode;
use bevy::prelude::*;

use crate::physics::PlatformerBody;
use crate::tilemap::{CameraModePreset, RoomBounds, WorldMap};

/// Trauma-based screen shake, applied on top of a camera follow system.
#[derive(Resource, Default, Debug, Clone)]
pub struct CameraShake {
    pub trauma: f32,
    pub timer: f32,
    pub last_offset: Vec2,
}

impl CameraShake {
    /// Adds trauma, keeping the total within `[0.0, 1.35]`.
    pub fn add(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).clamp(0.0, 1.35);
    }

    /// Advances the shake by `dt` seconds and returns this frame's camera offset.
    pub fn step(&mut self, dt: f32) -> Vec2 {
        if self.trauma <= 0.001 {
            self.trauma = 0.0;
            self.last_offset = Vec2::ZERO;
            return Vec2::ZERO;
        }
        self.timer += dt;
        let mag = (self.trauma * self.trauma) * 7.5;
        let ox = (self.timer * 73.0).sin() * mag;
        let oy = (self.timer * 97.0 + 1.3).cos() * mag;
        self.trauma = (self.trauma - 2.6 * dt).max(0.0);
        self.last_offset = Vec2::new(ox, oy);
        self.last_offset
    }
}

/// Marks the body the camera follows.
#[derive(Component, Default, Debug, Clone, Copy)]
pub struct CameraTarget;

/// How the camera follows its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraMode {
    SmoothFollow {
        deadzone: Vec2,
        lookahead: Vec2,
        smoothing: f32,
    },
    RoomSnap {
        transition_secs: f32,
    },
}

impl From<CameraModePreset> for CameraMode {
    fn from(preset: CameraModePreset) -> Self {
        match preset {
            CameraModePreset::RoomSnap { transition_secs } => Self::RoomSnap { transition_secs },
            CameraModePreset::SmoothFollow => Self::SmoothFollow {
                deadzone: Vec2::new(16.0, 12.0),
                lookahead: Vec2::new(24.0, 0.0),
                smoothing: 8.0,
            },
        }
    }
}

/// A pan between two rooms.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomTransition {
    pub from: Vec2,
    pub to: Vec2,
    pub elapsed: f32,
    pub duration: f32,
}

/// State of the camera driven by [`update_platformer_camera`].
#[derive(Resource, Debug, Clone)]
pub struct CameraRig {
    pub mode: CameraMode,
    pub current_room: Option<String>,
    pub transition: Option<RoomTransition>,
    pub fallback_viewport: Vec2,
    pub clamp_shake_to_room: bool,
    pub settled_pos: Vec2,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            mode: CameraMode::RoomSnap {
                transition_secs: 0.35,
            },
            current_room: None,
            transition: None,
            fallback_viewport: Vec2::new(320.0, 192.0),
            clamp_shake_to_room: false,
            settled_pos: Vec2::ZERO,
        }
    }
}

/// Size of the world area the camera shows, in world pixels.
///
/// `OrthographicProjection::area` is trusted only once Bevy has sized it from a
/// real viewport; before that it holds a 2x2 placeholder.
pub fn resolve_viewport_size(
    camera: &Camera,
    projection: Option<&Projection>,
    fallback: Vec2,
) -> Vec2 {
    let Some(Projection::Orthographic(ortho)) = projection else {
        return fallback;
    };
    if let ScalingMode::Fixed { width, height } = ortho.scaling_mode {
        return Vec2::new(width, height) * ortho.scale;
    }
    let area = ortho.area.size();
    if camera.logical_viewport_size().is_some() && area.min_element() > 2.5 {
        area
    } else {
        fallback
    }
}

/// The first room containing `pos`. Bounds are half-open, except on the far
/// edges of the world, so a shared border belongs to exactly one room.
pub fn find_room_for_point(
    rooms: &[RoomBounds],
    pos: Vec2,
    world_size: Vec2,
) -> Option<&RoomBounds> {
    let below = |v: f32, max: f32, world_max: f32| v < max || (v <= max && max >= world_max - 1e-3);
    rooms.iter().find(|room| {
        pos.cmpge(room.min).all()
            && below(pos.x, room.max.x, world_size.x)
            && below(pos.y, room.max.y, world_size.y)
    })
}

/// Keeps a view of size `view` centered at `center` inside `[min, max]`, and
/// centers it on every axis where the bounds are smaller than the view.
fn clamp_view(center: Vec2, view: Vec2, min: Vec2, max: Vec2) -> Vec2 {
    let axis = |center: f32, view: f32, min: f32, max: f32| {
        if max - min >= view {
            // Not `clamp`: rounding can put the lower limit above the upper one.
            center.max(min + view * 0.5).min(max - view * 0.5)
        } else {
            (min + max) * 0.5
        }
    };
    Vec2::new(
        axis(center.x, view.x, min.x, max.x),
        axis(center.y, view.y, min.y, max.y),
    )
}

/// Moves the first `Camera2d` after the [`CameraTarget`] body, or after the
/// first body when none is tagged, then applies [`CameraShake`] on top of
/// [`CameraRig::settled_pos`].
pub fn update_platformer_camera(
    time: Res<Time>,
    world_map: Option<Res<WorldMap>>,
    mut rig: ResMut<CameraRig>,
    mut shake: ResMut<CameraShake>,
    targets: Query<(&PlatformerBody, Option<&CameraTarget>)>,
    mut cameras: Query<(&Camera, Option<&Projection>, &mut Transform), With<Camera2d>>,
) {
    let Some(world_map) = world_map else {
        return;
    };
    let Some((body, _)) = targets
        .iter()
        .find(|(_, tag)| tag.is_some())
        .or_else(|| targets.iter().next())
    else {
        return;
    };
    let Some((camera, projection, mut transform)) = cameras.iter_mut().next() else {
        return;
    };

    let dt = time.delta_secs();
    let view = resolve_viewport_size(camera, projection, rig.fallback_viewport);
    let world_size = world_map.tilemap.world_size();
    // Bounds of the settled room, when the shake has to stay inside them.
    let mut shake_bounds = None;

    match rig.mode {
        CameraMode::SmoothFollow {
            deadzone,
            lookahead,
            smoothing,
        } => {
            rig.current_room = None;
            rig.transition = None;
            let focus = body.pos + lookahead * Vec2::new(body.facing, 1.0);
            let offset = focus - rig.settled_pos;
            let excess = offset - offset.clamp(-deadzone, deadzone);
            let next = rig.settled_pos + excess * (1.0 - (-smoothing * dt).exp());
            rig.settled_pos = clamp_view(next, view, Vec2::ZERO, world_size);
        }
        CameraMode::RoomSnap { transition_secs } => {
            let rooms = &world_map.rooms;
            if let Some(found) = find_room_for_point(rooms, body.pos, world_size)
                && rig.current_room.as_ref() != Some(&found.id)
            {
                // The first room is shown at once: there is nothing to pan from.
                if rig.current_room.is_some() {
                    rig.transition = Some(RoomTransition {
                        from: rig.settled_pos,
                        to: rig.settled_pos,
                        elapsed: 0.0,
                        duration: transition_secs,
                    });
                }
                rig.current_room = Some(found.id.clone());
            }

            // Outside all rooms the current one is held.
            let room = rooms
                .iter()
                .find(|room| rig.current_room.as_ref() == Some(&room.id));
            let (min, max) = room.map_or((Vec2::ZERO, world_size), |room| (room.min, room.max));
            let target = clamp_view(body.pos, view, min, max);

            let mut next = target;
            if let Some(pan) = rig.transition.as_mut() {
                pan.to = target;
                pan.elapsed += dt;
                if pan.elapsed < pan.duration {
                    let t = pan.elapsed / pan.duration;
                    next = pan.from.lerp(pan.to, t * t * (3.0 - 2.0 * t));
                } else {
                    rig.transition = None;
                }
            }
            rig.settled_pos = next;

            if rig.clamp_shake_to_room && rig.transition.is_none() {
                shake_bounds = room.map(|room| (room.min, room.max));
            }
        }
    }

    let mut position = rig.settled_pos + shake.step(dt);
    if let Some((min, max)) = shake_bounds {
        // Undersized axes keep shaking around the room center.
        let clamped = clamp_view(position, view, min, max);
        position = Vec2::select((max - min).cmpge(view), clamped, position);
    }
    transform.translation = position.extend(transform.translation.z);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};

    use super::*;
    use crate::tilemap::TileMap;

    /// A binary fraction, so timer and trauma arithmetic stay exact in `f32`.
    const DT: f32 = 1.0 / 64.0;

    fn assert_offset(actual: Vec2, expected: Vec2) {
        assert!(
            actual.abs_diff_eq(expected, 1e-4),
            "offset {actual:?}, expected {expected:?}"
        );
    }

    #[test]
    fn add_clamps_trauma_to_range() {
        let mut shake = CameraShake::default();
        shake.add(0.5);
        shake.add(0.25);
        assert_eq!(shake.trauma, 0.75);
        shake.add(5.0);
        assert_eq!(shake.trauma, 1.35);
        shake.add(-10.0);
        assert_eq!(shake.trauma, 0.0);
    }

    #[test]
    fn step_matches_broforce_offsets_and_decay() {
        let mut shake = CameraShake::default();
        shake.add(0.8);

        let first = shake.step(DT);
        assert_offset(first, Vec2::new(4.362_693, -4.547_238));
        assert_eq!(shake.last_offset, first);
        assert_eq!(shake.timer, 0.015_625);
        assert!((shake.trauma - 0.759_375).abs() < 1e-6);

        let second = shake.step(DT);
        assert_offset(second, Vec2::new(3.278_543, -1.608_759));
        assert_eq!(shake.timer, 0.031_25);
        assert!((shake.trauma - 0.718_75).abs() < 1e-6);
    }

    #[test]
    fn step_floors_decaying_trauma_at_zero() {
        let mut shake = CameraShake::default();
        shake.add(0.01);
        shake.step(DT);
        assert_eq!(shake.trauma, 0.0);
    }

    #[test]
    fn step_zeroes_negligible_trauma_without_advancing_time() {
        let mut shake = CameraShake {
            trauma: 0.001,
            timer: 2.0,
            last_offset: Vec2::new(3.0, -4.0),
        };
        assert_eq!(shake.step(DT), Vec2::ZERO);
        assert_eq!(shake.trauma, 0.0);
        assert_eq!(shake.last_offset, Vec2::ZERO);
        assert_eq!(shake.timer, 2.0);
    }

    /// Default `CameraRig::fallback_viewport`.
    const VIEW: Vec2 = Vec2::new(320.0, 192.0);

    fn room(id: &str, min: (f32, f32), max: (f32, f32)) -> RoomBounds {
        RoomBounds {
            id: id.to_owned(),
            min: min.into(),
            max: max.into(),
        }
    }

    /// Rooms `a` and `b`, side by side in a 640x384 world.
    fn two_rooms() -> Vec<RoomBounds> {
        vec![
            room("a", (0.0, 0.0), (320.0, 192.0)),
            room("b", (320.0, 0.0), (640.0, 192.0)),
        ]
    }

    /// A 640x384 world.
    fn world_map(rooms: Vec<RoomBounds>) -> WorldMap {
        sized_world_map(40, 24, rooms)
    }

    fn sized_world_map(cols: usize, rows: usize, rooms: Vec<RoomBounds>) -> WorldMap {
        WorldMap {
            tile_size: 16.0,
            tilemap: TileMap::new(cols, rows, 16.0),
            rooms,
            layers: Vec::new(),
            tilesets: Vec::new(),
            entities: Vec::new(),
            triggers: Vec::new(),
            source_dir: PathBuf::new(),
            dependencies: Vec::new(),
        }
    }

    fn body_at(x: f32, y: f32) -> PlatformerBody {
        PlatformerBody {
            pos: Vec2::new(x, y),
            ..default()
        }
    }

    /// Headless app running only the camera system, with one body and one camera.
    struct Scene {
        app: App,
        body: Entity,
        camera: Entity,
    }

    impl Scene {
        fn new(map: WorldMap, mode: CameraMode, pos: (f32, f32)) -> Self {
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<CameraShake>()
                .insert_resource(CameraRig { mode, ..default() })
                .insert_resource(map)
                .add_systems(Update, update_platformer_camera);
            let body = app.world_mut().spawn(body_at(pos.0, pos.1)).id();
            let camera = app
                .world_mut()
                .spawn((Camera2d, Transform::from_xyz(0.0, 0.0, 999.0)))
                .id();
            Self { app, body, camera }
        }

        fn step(&mut self, dt: f32) {
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(dt));
            self.app.update();
        }

        fn move_body(&mut self, x: f32, y: f32) {
            let mut body = self.app.world_mut().get_mut::<PlatformerBody>(self.body);
            body.as_mut().unwrap().pos = Vec2::new(x, y);
        }

        fn translation(&self) -> Vec3 {
            self.app
                .world()
                .get::<Transform>(self.camera)
                .unwrap()
                .translation
        }

        fn view_center(&self) -> Vec2 {
            self.translation().truncate()
        }

        fn rig(&self) -> &CameraRig {
            self.app.world().resource::<CameraRig>()
        }

        fn rig_mut(&mut self) -> Mut<'_, CameraRig> {
            self.app.world_mut().resource_mut::<CameraRig>()
        }

        fn shake(&self) -> &CameraShake {
            self.app.world().resource::<CameraShake>()
        }

        fn add_trauma(&mut self, amount: f32) {
            self.app
                .world_mut()
                .resource_mut::<CameraShake>()
                .add(amount);
        }
    }

    fn assert_near(actual: Vec2, expected: Vec2) {
        assert!(
            actual.abs_diff_eq(expected, 1e-3),
            "position {actual:?}, expected {expected:?}"
        );
    }

    /// Room mode with a one second pan, so `dt` equals transition progress.
    const ROOM: CameraMode = CameraMode::RoomSnap {
        transition_secs: 1.0,
    };

    fn follow(smoothing: f32) -> CameraMode {
        CameraMode::SmoothFollow {
            deadzone: Vec2::new(16.0, 12.0),
            lookahead: Vec2::new(24.0, 0.0),
            smoothing,
        }
    }

    /// Damping this strong reaches the desired position in one 0.25 s step.
    fn snappy_follow() -> CameraMode {
        CameraMode::SmoothFollow {
            deadzone: Vec2::ZERO,
            lookahead: Vec2::ZERO,
            smoothing: 1000.0,
        }
    }

    #[test]
    fn rig_and_preset_defaults() {
        let rig = CameraRig::default();
        assert_eq!(
            rig.mode,
            CameraMode::RoomSnap {
                transition_secs: 0.35
            }
        );
        assert_eq!(rig.fallback_viewport, VIEW);
        assert!(!rig.clamp_shake_to_room);
        assert_eq!(
            CameraMode::from(CameraModePreset::SmoothFollow),
            follow(8.0)
        );
        assert_eq!(
            CameraMode::from(CameraModePreset::RoomSnap {
                transition_secs: 0.5
            }),
            CameraMode::RoomSnap {
                transition_secs: 0.5
            }
        );
    }

    /// A camera whose render target is already known.
    fn sized_camera(width: u32, height: u32) -> Camera {
        Camera {
            computed: ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(width, height),
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        }
    }

    #[test]
    fn default_orthographic_area_falls_back() {
        let projection = Projection::Orthographic(OrthographicProjection::default_2d());
        for camera in [Camera::default(), sized_camera(1280, 768)] {
            assert_eq!(
                resolve_viewport_size(&camera, Some(&projection), VIEW),
                VIEW
            );
        }
        assert_eq!(resolve_viewport_size(&Camera::default(), None, VIEW), VIEW);
    }

    #[test]
    fn computed_area_is_used_once_the_viewport_is_known() {
        let mut ortho = OrthographicProjection::default_2d();
        ortho.scale = 0.5;
        ortho.update(800.0, 600.0);
        let projection = Projection::Orthographic(ortho);
        assert_eq!(
            resolve_viewport_size(&sized_camera(800, 600), Some(&projection), VIEW),
            Vec2::new(400.0, 300.0)
        );
        assert_eq!(
            resolve_viewport_size(&Camera::default(), Some(&projection), VIEW),
            VIEW
        );
    }

    fn fixed_projection(width: f32, height: f32, scale: f32) -> Projection {
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::Fixed { width, height },
            scale,
            ..OrthographicProjection::default_2d()
        })
    }

    #[test]
    fn fixed_scaling_mode_is_multiplied_by_scale() {
        let projection = fixed_projection(320.0, 192.0, 0.5);
        assert_eq!(
            resolve_viewport_size(&Camera::default(), Some(&projection), VIEW),
            Vec2::new(160.0, 96.0)
        );

        let mut scene = Scene::new(world_map(Vec::new()), ROOM, (0.0, 0.0));
        scene
            .app
            .world_mut()
            .entity_mut(scene.camera)
            .insert(projection);
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(80.0, 48.0));
    }

    #[test]
    fn room_borders_are_half_open_except_on_world_edges() {
        let world = Vec2::new(640.0, 384.0);
        let rooms = [
            room("a", (0.0, 0.0), (320.0, 192.0)),
            room("b", (320.0, 0.0), (640.0, 192.0)),
            room("top", (0.0, 192.0), (320.0, 384.0)),
        ];
        let id =
            |x, y| find_room_for_point(&rooms, Vec2::new(x, y), world).map(|room| room.id.as_str());
        assert_eq!(id(0.0, 0.0), Some("a"));
        assert_eq!(id(319.99, 100.0), Some("a"));
        assert_eq!(id(320.0, 100.0), Some("b"));
        assert_eq!(id(640.0, 100.0), Some("b"));
        assert_eq!(id(100.0, 192.0), Some("top"));
        assert_eq!(id(320.0, 192.0), None);
        assert_eq!(id(100.0, 384.0), Some("top"));
        assert_eq!(id(640.1, 100.0), None);
        assert_eq!(id(-0.1, 100.0), None);
    }

    #[test]
    fn smooth_follow_clamps_to_world_bounds() {
        let mut scene = Scene::new(world_map(Vec::new()), snappy_follow(), (5.0, 5.0));
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(160.0, 96.0));
        scene.move_body(10_000.0, 10_000.0);
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(480.0, 288.0));
    }

    #[test]
    fn smooth_follow_centers_a_world_smaller_than_the_view() {
        let map = sized_world_map(10, 6, Vec::new());
        let mut scene = Scene::new(map, snappy_follow(), (150.0, 10.0));
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(80.0, 48.0));
    }

    #[test]
    fn smooth_follow_damps_towards_the_deadzone_edge() {
        let mut scene = Scene::new(world_map(Vec::new()), follow(8.0), (300.0, 200.0));
        scene.rig_mut().settled_pos = Vec2::new(300.0, 200.0);
        // Lookahead puts the focus at x = 324, 8 px past the deadzone.
        scene.step(0.1);
        let alpha = 1.0 - (-0.8_f32).exp();
        assert_near(scene.view_center(), Vec2::new(300.0 + 8.0 * alpha, 200.0));
        assert_eq!(scene.rig().settled_pos, scene.view_center());

        scene.rig_mut().settled_pos = Vec2::new(300.0, 200.0);
        scene
            .app
            .world_mut()
            .get_mut::<PlatformerBody>(scene.body)
            .unwrap()
            .facing = -1.0;
        scene.step(0.1);
        assert_near(scene.view_center(), Vec2::new(300.0 - 8.0 * alpha, 200.0));
    }

    #[test]
    fn smooth_follow_rests_inside_the_deadzone() {
        let mut scene = Scene::new(world_map(Vec::new()), follow(8.0), (284.0, 210.0));
        scene.rig_mut().settled_pos = Vec2::new(300.0, 200.0);
        scene.step(0.1);
        assert_eq!(scene.view_center(), Vec2::new(300.0, 200.0));
    }

    #[test]
    fn room_snap_follows_inside_an_oversized_room() {
        let rooms = vec![room("hall", (0.0, 0.0), (640.0, 384.0))];
        let mut scene = Scene::new(world_map(rooms), ROOM, (400.0, 200.0));
        scene.step(0.25);
        assert_eq!(scene.translation(), Vec3::new(400.0, 200.0, 999.0));
        scene.move_body(10.0, 10.0);
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(160.0, 96.0));
        scene.move_body(630.0, 370.0);
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(480.0, 288.0));
    }

    #[test]
    fn room_snap_centers_each_undersized_axis() {
        let closet = vec![room("closet", (16.0, 32.0), (176.0, 128.0))];
        let mut scene = Scene::new(world_map(closet), ROOM, (20.0, 40.0));
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(96.0, 80.0));

        let duct = vec![room("duct", (0.0, 32.0), (640.0, 128.0))];
        let mut scene = Scene::new(world_map(duct), ROOM, (400.0, 40.0));
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(400.0, 80.0));
    }

    #[test]
    fn room_change_pans_with_smoothstep_easing() {
        let mut scene = Scene::new(world_map(two_rooms()), ROOM, (100.0, 50.0));
        // The first room is entered without a pan.
        scene.step(0.25);
        assert_eq!(scene.rig().current_room.as_deref(), Some("a"));
        assert_eq!(scene.rig().transition, None);
        assert_near(scene.view_center(), Vec2::new(160.0, 96.0));

        scene.move_body(330.0, 50.0);
        scene.step(0.25);
        assert_eq!(scene.rig().current_room.as_deref(), Some("b"));
        assert_eq!(
            scene.rig().transition,
            Some(RoomTransition {
                from: Vec2::new(160.0, 96.0),
                to: Vec2::new(480.0, 96.0),
                elapsed: 0.25,
                duration: 1.0,
            })
        );
        // smoothstep(0.25) = 0.15625
        assert_near(scene.view_center(), Vec2::new(210.0, 96.0));
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(320.0, 96.0));
        scene.step(0.5);
        assert_eq!(scene.rig().transition, None);
        assert_near(scene.view_center(), Vec2::new(480.0, 96.0));
    }

    #[test]
    fn mid_pan_room_change_retargets_from_the_current_position() {
        let mut scene = Scene::new(world_map(two_rooms()), ROOM, (100.0, 50.0));
        scene.step(0.25);
        scene.move_body(330.0, 50.0);
        scene.step(0.5);
        assert_near(scene.view_center(), Vec2::new(320.0, 96.0));

        scene.move_body(100.0, 50.0);
        scene.step(0.25);
        assert_eq!(scene.rig().current_room.as_deref(), Some("a"));
        let transition = scene.rig().transition.clone().unwrap();
        assert_eq!(transition.from, Vec2::new(320.0, 96.0));
        assert_eq!(transition.to, Vec2::new(160.0, 96.0));
        assert_eq!(transition.elapsed, 0.25);
        assert_near(scene.view_center(), Vec2::new(295.0, 96.0));
    }

    #[test]
    fn leaving_every_room_holds_the_current_one() {
        let mut scene = Scene::new(world_map(two_rooms()), ROOM, (400.0, 50.0));
        scene.step(0.25);
        scene.move_body(100.0, 300.0);
        scene.step(0.25);
        assert_eq!(scene.rig().current_room.as_deref(), Some("b"));
        assert_eq!(scene.rig().transition, None);
        assert_near(scene.view_center(), Vec2::new(480.0, 96.0));
    }

    #[test]
    fn a_map_without_rooms_follows_within_the_world() {
        let mut scene = Scene::new(world_map(Vec::new()), ROOM, (400.0, 370.0));
        scene.step(0.25);
        assert_eq!(scene.rig().current_room, None);
        assert_near(scene.view_center(), Vec2::new(400.0, 288.0));
    }

    #[test]
    fn switching_to_smooth_follow_drops_room_state() {
        let mut scene = Scene::new(world_map(two_rooms()), ROOM, (100.0, 50.0));
        scene.step(0.25);
        scene.move_body(330.0, 50.0);
        scene.step(0.25);
        assert!(scene.rig().transition.is_some());
        scene.rig_mut().mode = snappy_follow();
        scene.step(0.25);
        assert_eq!(scene.rig().current_room, None);
        assert_eq!(scene.rig().transition, None);
    }

    #[test]
    fn zero_duration_pan_is_immediate() {
        let mode = CameraMode::RoomSnap {
            transition_secs: 0.0,
        };
        let mut scene = Scene::new(world_map(two_rooms()), mode, (100.0, 50.0));
        scene.step(0.25);
        scene.move_body(330.0, 50.0);
        scene.step(0.0);
        assert_eq!(scene.rig().transition, None);
        assert_near(scene.view_center(), Vec2::new(480.0, 96.0));
    }

    #[test]
    fn zero_dt_does_not_advance_the_camera() {
        let mut scene = Scene::new(world_map(two_rooms()), ROOM, (100.0, 50.0));
        scene.step(0.25);
        scene.move_body(330.0, 50.0);
        scene.step(0.0);
        scene.step(0.0);
        assert_near(scene.view_center(), Vec2::new(160.0, 96.0));

        let mut scene = Scene::new(world_map(Vec::new()), follow(8.0), (500.0, 250.0));
        scene.rig_mut().settled_pos = Vec2::new(300.0, 200.0);
        scene.step(0.0);
        assert_eq!(scene.view_center(), Vec2::new(300.0, 200.0));
    }

    #[test]
    fn shake_offset_never_accumulates_into_the_settled_position() {
        let hall = vec![room("hall", (0.0, 0.0), (640.0, 384.0))];
        for mode in [ROOM, snappy_follow()] {
            let mut scene = Scene::new(world_map(hall.clone()), mode, (300.0, 200.0));
            scene.add_trauma(1.0);
            for _ in 0..4 {
                scene.step(1.0 / 64.0);
                assert_ne!(scene.shake().last_offset, Vec2::ZERO);
                assert_near(
                    scene.view_center(),
                    scene.rig().settled_pos + scene.shake().last_offset,
                );
            }
            // The last steps converge the damped mode, then the shake dies out.
            scene.step(1.0);
            scene.step(1.0);
            assert_near(scene.view_center(), Vec2::new(300.0, 200.0));
            assert_near(scene.rig().settled_pos, Vec2::new(300.0, 200.0));
        }
    }

    #[test]
    fn clamp_shake_to_room_keeps_the_view_inside() {
        // As tall as the view and wider than it, at the right edge.
        let rooms = vec![room("hall", (0.0, 0.0), (640.0, 192.0))];
        let shaken = |clamp: bool| {
            let mut scene = Scene::new(world_map(rooms.clone()), ROOM, (630.0, 50.0));
            scene.rig_mut().clamp_shake_to_room = clamp;
            scene.add_trauma(1.35);
            scene.step(1.0 / 64.0);
            (scene.view_center(), scene.shake().last_offset)
        };
        let (free, offset) = shaken(false);
        assert!(offset.x > 1.0 && offset.y < -1.0, "offset {offset:?}");
        assert_near(free, Vec2::new(480.0, 96.0) + offset);
        let (clamped, _) = shaken(true);
        assert_near(clamped, Vec2::new(480.0, 96.0));
    }

    #[test]
    fn clamp_shake_to_room_leaves_undersized_axes_shaking() {
        let closet = vec![room("closet", (0.0, 0.0), (160.0, 96.0))];
        let mut scene = Scene::new(world_map(closet), ROOM, (20.0, 20.0));
        scene.rig_mut().clamp_shake_to_room = true;
        scene.add_trauma(1.35);
        scene.step(1.0 / 64.0);
        assert_near(
            scene.view_center(),
            Vec2::new(80.0, 48.0) + scene.shake().last_offset,
        );
    }

    #[test]
    fn tagged_body_wins_over_untagged_bodies() {
        let rooms = vec![room("hall", (0.0, 0.0), (640.0, 384.0))];
        let mut scene = Scene::new(world_map(rooms), ROOM, (200.0, 100.0));
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(200.0, 100.0));
        scene
            .app
            .world_mut()
            .spawn((body_at(400.0, 250.0), CameraTarget));
        scene.step(0.25);
        assert_near(scene.view_center(), Vec2::new(400.0, 250.0));
    }

    #[test]
    fn camera_is_untouched_without_a_map_or_a_body() {
        let mut scene = Scene::new(world_map(Vec::new()), ROOM, (200.0, 100.0));
        scene.app.world_mut().remove_resource::<WorldMap>();
        scene.step(0.25);
        assert_eq!(scene.translation(), Vec3::new(0.0, 0.0, 999.0));

        let mut scene = Scene::new(world_map(Vec::new()), ROOM, (200.0, 100.0));
        scene.app.world_mut().despawn(scene.body);
        scene.step(0.25);
        assert_eq!(scene.translation(), Vec3::new(0.0, 0.0, 999.0));
    }
}
