//! The health of a boss at the top of the screen (`HealthBar`). Used by
//! `Satan` (`BossSatan`) and `BossTankBoss` (`Boss/Boss_Tank`, GR666).

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::beefy_satan::Satan;
use crate::bosses::{AlienGiantBossSandworm, BossTankBoss, DolfBoss, RailBoss};
use crate::parallax::ParallaxCamera;
use crate::triggers::{LevelCue, TriggerRuntime};

/// `LevelEventActionType.ShowHealthBar`.
pub const SHOW_BAR: i32 = 10;

const FULL: f32 = 252.0;
const HEIGHT: f32 = 4.0;
const FRAME: Vec2 = Vec2::new(255.0, 7.0);
/// Over the middle of the screen, above the HUD.
const PLACE: Vec3 = Vec3::new(0.0, 120.0, 520.0);
const RED: Color = Color::srgb(0.661_764_74, 0.0, 0.0);

#[derive(Component)]
pub struct HealthBar {
    red: f32,
    white: f32,
    /// `whiteBarDecayDelay`.
    delay: f32,
    /// `hideBecauseUnitIsDeadDelay`: nothing starts it anew.
    left: f32,
}

#[derive(Component, Clone, Copy)]
pub enum HealthGauge {
    Red,
    White,
}

impl HealthBar {
    /// `SetHealthBarSize`: the white bar follows the red one later.
    fn show(&mut self, share: f32, dt: f32) {
        let goal = share.clamp(0.0, 1.0) * FULL;
        if goal > self.red {
            self.red += (goal - self.red) * (5.0 * dt).min(1.0);
            self.white = self.red;
        } else if goal < self.red {
            if self.white <= self.red {
                self.delay = 0.3;
            }
            self.red = goal;
        }
        self.delay -= dt;
        if self.delay <= 0.0 {
            let white = (self.white - 40.0 * dt).clamp(goal, FULL);
            self.white = white + (goal - white) * dt.min(1.0);
        }
    }
}

fn spawn_bar(commands: &mut Commands, camera: Entity) {
    let bar = HealthBar {
        red: FULL,
        white: FULL,
        delay: 0.0,
        left: 3.0,
    };
    let gauge = |gauge, color, z| {
        (
            gauge,
            Sprite::from_color(color, Vec2::new(FULL, HEIGHT)),
            Anchor::CENTER_LEFT,
            Transform::from_xyz(FULL * -0.5, 0.0, z),
        )
    };
    commands.spawn((
        bar,
        Transform::from_translation(PLACE),
        Visibility::Hidden,
        ChildOf(camera),
        children![
            (
                Sprite::from_color(Color::BLACK, FRAME),
                Transform::from_xyz(0.0, 0.0, 0.1),
            ),
            gauge(HealthGauge::White, Color::WHITE, 0.2),
            gauge(HealthGauge::Red, RED, 0.3),
        ],
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn update_health_bar(
    time: Res<Time>,
    mut commands: Commands,
    mut cues: MessageReader<LevelCue>,
    triggers: Res<TriggerRuntime>,
    satan: Query<&Satan>,
    boss_tank: Query<&BossTankBoss>,
    rail_boss: Query<&RailBoss>,
    boss_worm: Query<&AlienGiantBossSandworm>,
    dolf: Query<&DolfBoss>,
    camera: Query<Entity, With<ParallaxCamera>>,
    mut bars: Query<(&mut HealthBar, &mut Visibility)>,
    mut gauges: Query<(&HealthGauge, &mut Sprite)>,
) {
    let is_called = cues.read().filter(|cue| cue.kind == SHOW_BAR).count() > 0;
    let health = satan
        .single()
        .ok()
        .map(|s| s.health())
        .or_else(|| boss_tank.single().ok().map(|b| b.health_percentage()))
        .or_else(|| rail_boss.single().ok().map(|b| b.health_percentage()))
        .or_else(|| boss_worm.single().ok().map(|w| w.health_percentage()))
        .or_else(|| dolf.single().ok().map(|d| d.health_percentage()));
    let Some(health) = health else {
        return;
    };
    let Ok((mut bar, mut shown)) = bars.single_mut() else {
        if is_called && let Ok(camera) = camera.single() {
            spawn_bar(&mut commands, camera);
        }
        return;
    };
    let is_over = health <= 0.0 && bar.left <= 0.0;
    let is_hidden = is_over || triggers.letterbox.amount() > 0.0;
    shown.set_if_neq(if is_hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
    if is_hidden {
        return;
    }
    let dt = time.delta_secs();
    if health <= 0.0 {
        bar.left -= dt;
    }
    bar.show(health, dt);
    for (gauge, mut sprite) in &mut gauges {
        let width = match gauge {
            HealthGauge::Red => bar.red,
            HealthGauge::White => bar.white,
        };
        sprite.custom_size = Some(Vec2::new(width, HEIGHT));
    }
}
