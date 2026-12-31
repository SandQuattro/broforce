//! The health of a boss at the top of the screen (`HealthBar`). Used by
//! `Satan` (`BossSatan`), `BossTankBoss`, `RailBoss`, `AlienGiantBossSandworm`,
//! and `DolfBoss`. Built on [`platformer_core::health_bar`].

use bevy::prelude::*;
pub use platformer_core::health_bar::{HealthBar, HealthBarStyle, HealthGauge, spawn_health_bar};

use crate::beefy_satan::Satan;
use crate::bosses::{AlienGiantBossSandworm, BossTankBoss, DolfBoss, RailBoss};
use crate::parallax::ParallaxCamera;
use crate::triggers::{LevelCue, TriggerRuntime};

/// `LevelEventActionType.ShowHealthBar`.
pub const SHOW_BAR: i32 = 10;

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
            spawn_health_bar(&mut commands, camera, HealthBarStyle::default());
        }
        return;
    };
    let is_hidden = bar.is_finished(health) || triggers.letterbox.amount() > 0.0;
    shown.set_if_neq(if is_hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
    if is_hidden {
        return;
    }
    bar.step(health, time.delta_secs());
    for (gauge, mut sprite) in &mut gauges {
        sprite.custom_size = Some(bar.gauge_size(*gauge));
    }
}
