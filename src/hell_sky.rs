//! What falls in the sky of Hell: `RainingDenizen` and `AnimateDenizen`.

use bevy::prelude::*;

use crate::assets::L1Piece;
use crate::parallax::{Looks, ParallaxCamera};
use crate::triggers::view_half;
use crate::vfx::next_unit;

/// How far beyond the edges of the view the sinners start and end.
const BEYOND: f32 = 200.0;
const FRAME_SECONDS: f32 = 0.1;

/// `RainingDenizen`: one of its two children falls past the view, again and again.
#[derive(Component)]
pub struct RainingDenizen {
    /// `fallspeedDefault * parallaxYM * 2`.
    usual_speed: f32,
    /// Pictures in the strip of the near ones.
    frames: u32,
    shown: Option<usize>,
    speed: f32,
    cooldown: f32,
    age: f32,
}

impl RainingDenizen {
    /// `None` for the other `parallaxDecorations`.
    pub fn of(variation: i32, factor: f32) -> Option<Self> {
        let (speed, frames) = match variation {
            4 => (33.0, 1),
            5 => (90.0, 1),
            6 => (400.0, 3),
            _ => return None,
        };
        Some(Self {
            usual_speed: speed * factor * 2.0,
            frames,
            shown: None,
            speed: 0.0,
            cooldown: 0.0,
            age: 0.0,
        })
    }

    /// `Reset`: one of the two starts to fall from the height `y` above the root.
    fn start(&mut self, y: f32, children: &Children, kinds: &mut Kinds, seed: &mut u32) -> usize {
        let kind = usize::from(next_unit(seed) <= 0.5);
        self.shown = Some(kind);
        self.speed = self.usual_speed * (0.8 + 0.3 * next_unit(seed));
        if let Ok((mut sprite, mut at, mut visibility)) = kinds.get_mut(children[kind]) {
            sprite.flip_x = !sprite.flip_x;
            at.translation.y = y;
            *visibility = Visibility::Inherited;
        }
        kind
    }
}

type Kinds<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Sprite,
        &'static mut Transform,
        &'static mut Visibility,
    ),
    (Without<RainingDenizen>, Without<ParallaxCamera>),
>;

/// `denizen1` or `denizen2`, hidden until its turn.
pub fn denizen(piece: &L1Piece) -> impl Bundle {
    let sprite = Sprite {
        image: piece.image.clone(),
        custom_size: Some(piece.size),
        ..default()
    };
    let at = Transform::from_xyz(piece.center.x, 0.0, 0.0);
    (sprite, at, Visibility::Hidden, Looks::of(piece))
}

pub fn rain_denizens(
    time: Res<Time>,
    camera: Query<&Transform, (With<ParallaxCamera>, Without<RainingDenizen>)>,
    mut seed: Local<u32>,
    mut denizens: Query<(&mut RainingDenizen, &Transform, &Children)>,
    mut kinds: Kinds,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let dt = time.delta_secs();
    let reach = view_half(camera).y + BEYOND;
    for (mut denizen, root, children) in &mut denizens {
        denizen.age += dt;
        let kind = match denizen.shown {
            Some(kind) => {
                let Ok((_, mut at, mut visibility)) = kinds.get_mut(children[kind]) else {
                    continue;
                };
                at.translation.y -= denizen.speed * dt;
                let y = root.translation.y + at.translation.y;
                if denizen.cooldown >= 0.0 {
                    denizen.cooldown -= dt;
                    kind
                } else if y >= camera.translation.y - reach {
                    kind
                } else {
                    denizen.cooldown = 2.0 + (next_unit(&mut seed) * 4.0).floor();
                    *visibility = Visibility::Hidden;
                    let y = camera.translation.y + reach - root.translation.y;
                    denizen.start(y, children, &mut kinds, &mut seed)
                }
            }
            None => denizen.start(0.0, children, &mut kinds, &mut seed),
        };
        if let Ok((mut sprite, ..)) = kinds.get_mut(children[kind])
            && denizen.frames > 1
        {
            let frame = (denizen.age / FRAME_SECONDS) as u32 % denizen.frames;
            sprite.rect = sprite.custom_size.map(|size| {
                let corner = Vec2::new(size.x * frame as f32, 0.0);
                Rect::from_corners(corner, corner + size)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{L1Background, local_assets_dir};
    use crate::level::{Doodad, LevelData};
    use crate::parallax::{ParallaxXOffset, spawn_background, update_parallax_layers};
    use std::time::Duration;

    const CAMERA: Vec2 = Vec2::new(1000.0, 600.0);
    const PLACE: (i32, i32) = (60, 40);

    /// The sky of Hell with one falling sinner.
    fn sky(variation: i32) -> App {
        let root = local_assets_dir();
        let mut level = crate::level::load_mission_level(&root, 14);
        let (x, y) = PLACE;
        level.doodads = vec![Doodad {
            x,
            y,
            dtype: 81,
            variation,
        }];
        sky_of(&level)
    }

    fn sky_of(level: &LevelData) -> App {
        let mut images = Assets::<Image>::default();
        let bg = L1Background::load_for_level(&local_assets_dir(), level, &mut images);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ParallaxXOffset>()
            .add_systems(Update, (update_parallax_layers, rain_denizens).chain());
        let at = Transform::from_translation(CAMERA.extend(0.0));
        app.world_mut().spawn((ParallaxCamera, at));
        spawn_background(&mut app.world_mut().commands(), &bg, level, CAMERA);
        app.world_mut().flush();
        app
    }

    fn step(app: &mut App, seconds: f32) {
        let mut time = app.world_mut().resource_mut::<Time>();
        time.advance_by(Duration::from_secs_f32(seconds));
        app.update();
    }

    /// The picture that is seen: its place, its rectangle, and whether it is mirrored.
    fn seen(app: &mut App) -> (Handle<Image>, Vec2, Option<Rect>, bool) {
        let mut roots = app
            .world_mut()
            .query_filtered::<(&Transform, &Children), With<RainingDenizen>>();
        let (root, kinds) = roots.single(app.world()).unwrap();
        let world = app.world();
        let mut shown = kinds
            .iter()
            .filter(|kind| world.get::<Visibility>(*kind) != Some(&Visibility::Hidden));
        let kind = shown.next().unwrap();
        assert_eq!(shown.next(), None);
        let sprite = world.get::<Sprite>(kind).unwrap();
        let at = root.translation + world.get::<Transform>(kind).unwrap().translation;
        (
            sprite.image.clone(),
            at.truncate(),
            sprite.rect,
            sprite.flip_x,
        )
    }

    /// `fallspeed * parallaxYM * 2`, from the height of the doodad.
    #[test]
    fn sinners_fall_at_the_speed_of_their_depth() {
        for (variation, usual, factor) in [(4, 33.0, 0.7), (5, 90.0, 0.44), (6, 400.0, 0.2)] {
            let mut app = sky(variation);
            step(&mut app, 0.0);
            let start = seen(&mut app).1;
            let base = Vec2::new(PLACE.0 as f32, PLACE.1 as f32) * 16.0;
            let wanted = base.lerp(CAMERA, factor);
            assert!((start.y - wanted.y).abs() < 0.01, "{variation}: {start}");
            assert!((start.x - wanted.x).abs() < 3.0, "{variation}: {start}");

            step(&mut app, 0.5);
            let end = seen(&mut app).1;
            assert_eq!(end.x, start.x);
            let speed = (start.y - end.y) / 0.5 / (usual * factor * 2.0);
            assert!((0.8..=1.1).contains(&speed), "{variation}: {speed}");
        }
    }

    /// 200 px below the view the next one starts 200 px above it, but two to
    /// five seconds after the one before at the earliest.
    #[test]
    fn sinners_come_again_from_above() {
        let mut app = sky(6);
        // They would fall through this small view in 2.4 to 3.3 seconds.
        let mut cameras = app
            .world_mut()
            .query_filtered::<&mut Transform, With<ParallaxCamera>>();
        let mut camera = cameras.single_mut(app.world_mut()).unwrap();
        camera.scale = Vec3::splat(0.1);
        let half = view_half(&camera);
        let (bottom, top) = (CAMERA.y - half.y - 200.0, CAMERA.y + half.y + 200.0);
        step(&mut app, 0.0);
        let mut before = seen(&mut app);
        let (mut ages, mut age, mut looks) = (vec![], 0.0_f32, vec![]);
        while ages.len() < 30 {
            step(&mut app, 0.05);
            age += 0.05;
            let now = seen(&mut app);
            if now.1.y > before.1.y {
                assert!(before.1.y < bottom + 10.0, "{}", before.1.y);
                assert!((now.1.y - top).abs() < 0.01, "{}", now.1.y);
                let look = (now.0.clone(), now.3);
                if !looks.contains(&look) {
                    looks.push(look);
                }
                ages.push(std::mem::take(&mut age));
            }
            before = now;
        }
        // Both kinds, and each of them mirrored every other time.
        assert_eq!(looks.len(), 4);
        // The first one has no pause and starts lower.
        let (min, max) = ages[1..]
            .iter()
            .fold((9.0_f32, 0.0_f32), |(min, max), &age| {
                (min.min(age), max.max(age))
            });
        assert!(min > 2.3 && min < 3.4, "{min}");
        assert!(max > 4.8 && max < 5.2, "{max}");
    }

    /// `AnimateDenizen`: three pictures of a tenth of a second.
    #[test]
    fn only_the_near_sinners_move() {
        let mut app = sky(6);
        step(&mut app, 0.05);
        let mut frames = vec![];
        for _ in 0..4 {
            let rect = seen(&mut app).2.unwrap();
            frames.push((rect.min.x / rect.width()).round() as i32);
            step(&mut app, 0.1);
        }
        assert_eq!(frames, [0, 1, 2, 0]);

        let mut far = sky(4);
        step(&mut far, 0.05);
        assert_eq!(seen(&mut far).2, None);
    }

    #[test]
    fn sinners_fall_in_the_levels_of_hell() {
        for (mission, wanted) in [(14, 43), (16, 16)] {
            let level = crate::level::load_mission_level(&local_assets_dir(), mission);
            let mut app = sky_of(&level);
            let mut denizens = app.world_mut().query::<&RainingDenizen>();
            assert_eq!(denizens.iter(app.world()).count(), wanted);
        }
    }
}
