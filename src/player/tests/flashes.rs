//! `FullScreenFlashEffect`: which attacks light up the whole picture.

use super::*;

/// The flashes while the hero holds a button for `seconds`.
fn flashes(id: usize, press: fn(bool) -> PlayerInput, seconds: f32) -> Vec<(Option<Vec2>, f32)> {
    let mut app = bro_app(id);
    step_app(&mut app, PlayerInput::default());
    let mut seen = vec![];
    for frame in 0..(seconds * 60.0) as u32 {
        step_app(&mut app, press(frame == 0));
        let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        seen.extend(events.drain().filter_map(|event| match event {
            VfxEvent::HotFlash { pos, strength } => Some((Some(pos), strength)),
            VfxEvent::Lightning { strength } => Some((None, strength)),
            _ => None,
        }));
    }
    seen
}

fn fire(first: bool) -> PlayerInput {
    PlayerInput {
        fire_held: true,
        fire_just_pressed: first,
        ..default()
    }
}

fn special(first: bool) -> PlayerInput {
    PlayerInput {
        special_just_pressed: first,
        ..default()
    }
}

#[test]
fn a_shot_of_toll_broad_is_hot_and_one_of_broden_is_lightning() {
    let hot = flashes(46, fire, 0.2);
    assert_eq!(hot.len(), 1);
    assert!(hot[0].0.is_some_and(|pos| pos.x > 48.0), "at the muzzle");
    assert_eq!(hot[0].1, 0.5);
    assert_eq!(flashes(30, fire, 0.05), [(None, 0.3)]);
    // Rambro's rifle does not flash.
    assert_eq!(flashes(0, fire, 0.5), []);
}

#[test]
fn the_shock_waves_flash_hot() {
    for id in [17, 44] {
        let seen = flashes(id, special, 2.5);
        assert_eq!(seen.len(), 1, "bro {id}");
        assert_eq!(seen[0].1, 1.0, "bro {id}");
    }
}
