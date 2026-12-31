//! The image effect `BloomAndLensFlares` of the level, and its look on the
//! cutscene cards, built on [`platformer_core::glow`].

use bevy::prelude::*;
pub use platformer_core::glow::{CardLook, Glow, GlowRenderPlugin as GlowPlugin};

use crate::boss_cutscene::BossCard;
use crate::cutscene::CutsceneState;
use crate::layers::OverlayCamera;
use crate::menu::{GameScreen, is_playing};

/// The glow of the cards.
const CARD_GLOW: Glow = Glow {
    intensity: 0.9,
    threshold: 0.31,
};

/// `CutsceneFirstWurm` has the effects on the camera of its sprites, too.
const FIRST_WURM: usize = 103;

/// Switches the effects on and off with the card.
pub fn update_card_look(
    mut commands: Commands,
    screen: Option<Res<GameScreen>>,
    state: Res<CutsceneState>,
    boss: Res<BossCard>,
    cam_q: Query<(Entity, Option<&CardLook>), With<OverlayCamera>>,
) {
    let runs = if boss.id() == Some(FIRST_WURM) { 2 } else { 1 };
    let wanted = (state.active && is_playing(screen)).then_some(CardLook(runs));
    for (camera, current) in &cam_q {
        if current.copied() != wanted {
            match wanted {
                Some(look) => commands.entity(camera).insert((look, CARD_GLOW)),
                None => commands.entity(camera).remove::<(CardLook, Glow)>(),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boss_cutscene::start_boss_cutscene;
    use crate::cutscene::CutsceneQueue;
    use crate::parallax::ParallaxCamera;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<CutsceneState>()
            .init_resource::<CutsceneQueue>()
            .init_resource::<BossCard>()
            .init_resource::<Assets<Image>>()
            .insert_resource(GameScreen::Playing)
            .add_systems(Update, (start_boss_cutscene, update_card_look).chain());
        let camera = app.world_mut().spawn((ParallaxCamera, OverlayCamera)).id();
        (app, camera)
    }

    fn look(app: &mut App, camera: Entity) -> Option<u32> {
        app.update();
        app.world().get::<CardLook>(camera).map(|look| look.0)
    }

    #[test]
    fn effects_last_as_long_as_the_card() {
        let (mut app, camera) = app();
        assert_eq!(look(&mut app, camera), None);
        app.world_mut().resource_mut::<CutsceneState>().active = true;
        assert_eq!(look(&mut app, camera), Some(1), "the card of a bro");
        app.insert_resource(GameScreen::MainMenu);
        assert_eq!(look(&mut app, camera), None);
        app.insert_resource(GameScreen::Playing);
        assert_eq!(look(&mut app, camera), Some(1));
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        assert_eq!(look(&mut app, camera), None);
    }

    #[test]
    fn first_wurm_has_the_effects_twice() {
        for (id, runs) in [(105, 1), (FIRST_WURM, 2)] {
            let (mut app, camera) = app();
            app.world_mut().resource_mut::<CutsceneQueue>().0 = Some(id);
            assert_eq!(look(&mut app, camera), Some(runs), "card {id}");
        }
    }
}
