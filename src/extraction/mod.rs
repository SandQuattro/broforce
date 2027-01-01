//! The end of a mission: the call of the helicopter ([`crate::helicopter`]), the
//! explosions behind the hero, and the original `"AREA LIBERATED"` victory screen
//! (`LevelOverScreen.cs` + `UnlockDisplay.cs` + `End level screen` prefab).
//!
//! Victory screen layout reversed from `End level screen` (`LevelOverScreen.cs`):
//! - `TopTear` (`VictoryScreenTearTop`) & `BottomTear` (`VictoryScreenTearBottom`)
//!   black torn comic borders framing the live getaway & fortress explosions.
//! - Waving bright US flag (`flagUSBright` + scrolling `flagShadows`) behind
//!   the US-flag-filled 3D `"AREA LIBERATED"` title (`areaLiberated` +
//!   `areaLiberatedMask` + `flagUSBright`).
//! - Right-hand sliding `VictoryHolder` (`Lerp(..., dt * 10)`) with three white
//!   comic cards (`MenuSelectBarWhiteFilled`):
//!   1. `DeathsPanel`: fallen Mook corpses slamming in rows + kill tally.
//!   2. `TimePanel`: counting-up mission timer in crimson red (`rgb(0.904, 0.007, 0.100)`).
//!   3. `UnlocksPanel`: `UnlockDisplay` upcoming bro portrait + rescue progress
//!      bar + alternating `"N MORE RESCUES TO NEXT UNLOCK"` / `"PRESS FIRE TO CONTINUE"`
//!      cycling Red -> White -> Blue -> White.
//! - Bottom-left `ReadyPlayersPanel`: blue `P1` (`rgb(0.0, 0.42, 1.0)`) with
//!   waving `pixelFlag`.

mod overlay;
mod systems;
#[cfg(test)]
mod tests;

use std::path::Path;

use bevy::prelude::*;

use crate::assets::{local_assets_dir, read_rgba_file, rgba_to_image};
use crate::flight::Flight;
use crate::flow::MissionFail;
use crate::menu::GameScreen;
use crate::player::BroUnlocks;
use crate::save::CampaignProgress;
use crate::world_map::progress::{Journey, next_mission};

pub use overlay::animate_victory_overlay;
#[cfg(test)]
pub use systems::LevelFade;
pub use systems::{blow_up_level, debug_trigger_extraction, leave_level, update_extraction};

pub const Z_HELI: f32 = -70.0;

/// `winTimer`.
pub(super) const BANNER_DELAY: f32 = 2.0;
pub(super) const VICTORY_AUTO_RESTART: f32 = 14.0;
pub(super) const VICTORY_SKIP_DELAY: f32 = BANNER_DELAY + 0.85;
/// `MinibossEndCheck`: how long the 15 blasts take, and how long nothing hurts
/// the hero.
pub(super) const MINIBOSS_BLASTS: f32 = 3.1;
pub(super) const MINIBOSS_SHIELD: f32 = 30.0;
/// How fast the camera leaves the wreck.
pub(super) const WRECK_VIEW_SPEED: f32 = 60.0;
pub(super) const SHADOW_TILE_W: f32 = 512.0;
pub(super) const MAX_KILL_ICONS: usize = 20;

#[derive(Resource, Clone, Default)]
pub struct ExtractionSprites {
    pub body: Handle<Image>,
    pub rotor: Handle<Image>,
    pub rotor_bloody: Handle<Image>,
    pub tail_blade: Handle<Image>,
    pub ladder_rung: Handle<Image>,
    pub area_liberated: Handle<Image>,
    pub tear_top: Handle<Image>,
    pub tear_bottom: Handle<Image>,
    pub panel: Handle<Image>,
    pub flag_bright: Handle<Image>,
    pub flag_shadows: Handle<Image>,
    pub pixel_flag: Handle<Image>,
    pub mook_body: Handle<Image>,
    pub satan_body: Handle<Image>,
}

impl ExtractionSprites {
    #[cfg(test)]
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        Self::load_with_bodies(root, images, None)
    }

    /// Loads extraction sprites while reusing `mook_body` and `satan` handles
    /// from [`DoodadSprites`] instead of duplicating 6 MB of GPU textures.
    pub fn load_with_doodads(
        root: &Path,
        images: &mut Assets<Image>,
        doodads: &crate::doodads::DoodadSprites,
    ) -> Self {
        Self::load_with_bodies(
            root,
            images,
            Some((doodads.mook_body.clone(), doodads.satan.clone())),
        )
    }

    /// Refreshes the shared `mook_body` and `satan_body` handles after
    /// `DoodadSprites` is reloaded for a new level.
    pub fn sync_from_doodads(&mut self, doodads: &crate::doodads::DoodadSprites) {
        self.mook_body = doodads.mook_body.clone();
        self.satan_body = doodads.satan.clone();
    }

    fn load_with_bodies(
        root: &Path,
        images: &mut Assets<Image>,
        shared: Option<(Handle<Image>, Handle<Image>)>,
    ) -> Self {
        let load = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(err) => {
                    error!(%err);
                    images.add(rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false))
                }
            }
        };
        let (mook_body, satan_body) = match shared {
            Some(pair) => pair,
            None => (
                load("enemies/mook_body.rgba", images),
                load("enemies/satan_body.rgba", images),
            ),
        };
        Self {
            body: load("props/heli_spin_sheet.rgba", images),
            rotor: load("props/heli_rotor_sheet.rgba", images),
            rotor_bloody: load("props/heli_rotor_bloody.rgba", images),
            tail_blade: load("props/heli_tail_blade.rgba", images),
            ladder_rung: load("props/heli_ladder_rung.rgba", images),
            area_liberated: load("props/area_liberated.rgba", images),
            tear_top: load("props/victory_tear_top.rgba", images),
            tear_bottom: load("props/victory_tear_bottom.rgba", images),
            panel: load("props/victory_panel.rgba", images),
            flag_bright: load("props/victory_flag_bright.rgba", images),
            flag_shadows: load("cutscenes/flag_shadows.rgba", images),
            pixel_flag: load("props/pixel_flag.rgba", images),
            mook_body,
            satan_body,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExtractionPhase {
    #[default]
    Inactive,
    /// A helicopter flies to the last checkpoint or waits there.
    Called,
    /// The hero hangs on a fake extraction helicopter (`onlyTriggersCanWinLevel`),
    /// ascending without ending the level or triggering explosions/victory UI.
    FakeRide,
    /// The hero hangs on its ladder.
    Leaving,
    /// The level is over without a helicopter.
    Won,
}

/// `Helicopter.Enter`: where a helicopter is called to, and when it sets out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeliOrder {
    pub pickup: Vec2,
    pub delay: f32,
    /// `HelicopterFake`: summoned by `LevelEventActionType.CallFakeHelicopter (20)`.
    pub fake: bool,
}

/// What the camera looks at when the hero has left, also beyond the level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlightView {
    /// `HeroController.GetGetFollowPosition`.
    Follows(Vec2),
    /// `CameraFollowMode.PanUpward`.
    Rises,
}

#[derive(Resource, Default)]
pub struct ExtractionState {
    pub phase: ExtractionPhase,
    pub timer: f32,
    pub overlay_spawned: bool,
    /// The next helicopter.
    pub order: Option<HeliOrder>,
    /// Last helicopter order issued (retained after `board_helicopters` takes `order`
    /// so online Host can reliably replicate the pickup coordinates to Clients).
    pub last_order: Option<(Vec2, bool)>,
    /// `Map.helicopterCallCount`.
    pub flights: u32,
    pub view: Option<FlightView>,
    /// `Map.StartLevelEndExplosions`.
    blows_up: bool,
    /// Seconds until the level is over.
    ends_in: Option<f32>,
    /// `SetAllHeroesInvulnerable`, which the hero has not got yet.
    shield: f32,
    /// The camera looks at the end of a miniboss.
    pub wreck: Option<Vec2>,
    in_portal: bool,
    /// `LevelOverScreen.PlayerReadyFlag[0..4]`: which joined co-op players
    /// have pressed Fire on the `"AREA LIBERATED"` screen.
    pub ready_players: [bool; crate::coop::MAX_LOCAL_PLAYERS],
    /// Player slots (`0..4`) that were hanging on the extraction helicopter
    /// ladder when it took off (`HeroController.PlayerIsOnHelicopter`).
    pub boarded_slots: [bool; crate::coop::MAX_LOCAL_PLAYERS],
}

impl ExtractionState {
    /// `GameModeController.LevelFinish` in `delay` seconds.
    pub fn finish_in(&mut self, delay: f32) {
        self.ends_in.get_or_insert(delay);
    }

    /// `MinibossEndCheck`, for as long as the dead miniboss falls and blows up.
    pub fn finish_miniboss(&mut self, wreck: Vec2) {
        if self.wreck.is_none() {
            self.finish_in(MINIBOSS_BLASTS);
            self.protect(MINIBOSS_SHIELD);
        }
        if !self.is_over() {
            self.wreck = Some(wreck + Vec2::new(0.0, 24.0));
        }
    }

    /// `HeroController.SetAllHeroesInvulnerable`.
    pub fn protect(&mut self, seconds: f32) {
        self.shield = seconds;
    }

    /// `IsLevelFinished`.
    pub fn is_over(&self) -> bool {
        matches!(self.phase, ExtractionPhase::Leaving | ExtractionPhase::Won)
    }

    /// `CheckPoint` of the last one.
    pub fn call(&mut self, checkpoint: Vec2) {
        self.call_at(checkpoint - Vec2::X * 10.0);
    }

    /// `LevelEventActionType.CallHelicopter`: summons the extraction helicopter
    /// directly over `point` (`Map.GetBlockCenter(pos)`).
    pub fn call_at(&mut self, point: Vec2) {
        if self.phase == ExtractionPhase::Inactive {
            self.phase = ExtractionPhase::Called;
            self.order = Some(HeliOrder {
                pickup: point,
                delay: 0.0,
                fake: false,
            });
            self.last_order = Some((point, false));
        }
    }

    /// `LevelEventActionType.CallFakeHelicopter (20)`: `Map.CallFakeHelicopter`
    /// summons `HelicopterFake` over `point` (does not respawn if shot down and
    /// does not finish the level on board).
    pub fn call_fake_at(&mut self, point: Vec2) {
        if self.phase == ExtractionPhase::Inactive {
            self.phase = ExtractionPhase::Called;
        }
        self.order = Some(HeliOrder {
            pickup: point,
            delay: 0.0,
            fake: true,
        });
        self.last_order = Some((point, true));
    }

    /// `HeroController.AttachHeroToHelicopter` and `LevelFinish`.
    pub fn fly_away(&mut self, feet: Vec2) {
        self.phase = ExtractionPhase::Leaving;
        self.timer = 0.0;
        self.blows_up = true;
        self.view = Some(FlightView::Follows(feet));
        self.protect(f32::INFINITY);
    }

    /// `HeroController.AttachHeroToHelicopter` when `onlyTriggersCanWinLevel`:
    /// rides the helicopter upward without finishing the level or starting explosions.
    pub fn fly_away_fake(&mut self, feet: Vec2) {
        self.phase = ExtractionPhase::FakeRide;
        self.timer = 0.0;
        self.view = Some(FlightView::Follows(feet));
        self.protect(f32::INFINITY);
    }

    /// `HeroController.DetachHeroFromHelicopter` from a fake extraction helicopter:
    /// drops the hero back into live play without winning the level.
    pub fn fall_off_fake(&mut self) {
        self.phase = ExtractionPhase::Called;
        self.view = None;
    }

    /// `HeroController.DetachHeroFromHelicopter`: the level stays won.
    pub fn fall_off(&mut self) {
        self.phase = ExtractionPhase::Won;
    }

    /// `HeroController.GetGetFollowPosition` with a hero on a helicopter.
    pub fn look_after(&mut self, hero: Vec2, dt: f32) {
        let speed = if self.timer < 2.0 { 2.0 } else { 15.0 };
        if let Some(FlightView::Follows(view)) = &mut self.view {
            if self.timer < 0.5 {
                view.y += 12.0 * dt;
            } else {
                *view = view.lerp(hero + Vec2::new(192.0, 32.0), dt * speed);
            }
        }
    }

    /// `SuckIntoPortal` and `LevelFinish`.
    pub fn leave_through_portal(&mut self) {
        self.phase = ExtractionPhase::Won;
        self.timer = 0.0;
        self.in_portal = true;
        self.blows_up = true;
        self.protect(f32::INFINITY);
    }

    /// The hero hangs on the ladder or spins in the portal.
    pub fn is_boarded(&self) -> bool {
        matches!(
            self.phase,
            ExtractionPhase::Leaving | ExtractionPhase::FakeRide
        ) || self.in_portal
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct ExtractionMenu<'w> {
    pub stats: Option<Res<'w, crate::menu::MissionStats>>,
    pub screen: Option<ResMut<'w, crate::menu::GameScreen>>,
    pub campaign: Option<ResMut<'w, crate::level::CampaignState>>,
    pub campaign_kind: Option<ResMut<'w, crate::level::CampaignKind>>,
    pub menu_state: Option<ResMut<'w, crate::menu::MenuState>>,
    pub unlocks: Option<Res<'w, BroUnlocks>>,
    pub progress: Option<ResMut<'w, CampaignProgress>>,
    pub flight: Option<ResMut<'w, Flight>>,
    pub credits: Option<ResMut<'w, crate::credits::Credits>>,
    pub journey: Option<ResMut<'w, Journey>>,
    pub extra: Option<ResMut<'w, crate::extra_modes::ExtraModeState>>,
    pub editor: Option<ResMut<'w, crate::editor::EditorState>>,
}

impl ExtractionMenu<'_> {
    /// The next mission with the same bro, after a flight if it is elsewhere.
    /// The missions from the map lead back to it from a liberated territory.
    pub(super) fn go_on(&mut self, fail: &mut MissionFail) {
        if let Some(editor) = self.editor.as_deref_mut()
            && editor.is_custom_play()
        {
            match editor.play_mode {
                crate::editor::CustomPlayMode::EditorPlaytest => {
                    editor.stop_custom_play();
                    editor.stage_dirty = true;
                    editor.status_msg = "PLAYTEST CLEARED! [S] TO SAVE".to_string();
                    if let Some(screen) = self.screen.as_deref_mut() {
                        *screen = GameScreen::Editor;
                    }
                    return;
                }
                crate::editor::CustomPlayMode::ProcGen => {
                    editor.procgen_stage += 1;
                    editor.procgen_seed = editor.procgen_seed.wrapping_add(1);
                    editor.procgen_biome = (editor.procgen_biome + 1) % 7;
                    if let Some(ms) = self.menu_state.as_deref_mut() {
                        ms.keep_bro_on_restart = true;
                    }
                    fail.restart = true;
                    return;
                }
                crate::editor::CustomPlayMode::CustomCampaign => {
                    if editor.custom_index + 1 < editor.custom_levels.len() {
                        editor.custom_index += 1;
                        if let Some(ms) = self.menu_state.as_deref_mut() {
                            ms.keep_bro_on_restart = true;
                        }
                        fail.restart = true;
                    } else {
                        editor.stop_custom_play();
                        editor.status_msg = "CUSTOM CAMPAIGN COMPLETE!".to_string();
                        if let Some(screen) = self.screen.as_deref_mut() {
                            *screen = GameScreen::CustomCampaigns;
                        }
                    }
                    return;
                }
                crate::editor::CustomPlayMode::Off => {}
            }
        }
        if let Some(extra) = self.extra.as_deref_mut()
            && extra.is_explosion_run()
        {
            extra.wins_in_a_row += 1;
            extra.course_index = (extra.course_index + 1) % crate::level::RACE_COURSES.len().max(1);
            extra.reset_level_runtime();
            if let Some(ms) = self.menu_state.as_deref_mut() {
                ms.keep_bro_on_restart = true;
            }
            fail.restart = true;
            return;
        }
        let Some(camp) = self.campaign.as_deref_mut() else {
            fail.restart = true;
            return;
        };
        if let Some(ms) = self.menu_state.as_deref_mut() {
            ms.keep_bro_on_restart = true;
        }
        if let Some(kind) = self
            .campaign_kind
            .as_deref()
            .copied()
            .filter(|&k| k != crate::level::CampaignKind::WorldMap)
        {
            if camp.index + 1 >= kind.mission_count() {
                if kind == crate::level::CampaignKind::Arcade
                    && let Some(prog) = self.progress.as_deref_mut()
                {
                    prog.set_arcade_level(0);
                }
                if let Some(ck) = self.campaign_kind.as_deref_mut() {
                    *ck = crate::level::CampaignKind::WorldMap;
                }
                camp.index = 0;
                if let Some(credits) = self.credits.as_deref_mut() {
                    credits.is_due = true;
                } else if let Some(screen) = self.screen.as_deref_mut() {
                    *screen = GameScreen::MainMenu;
                }
                return;
            }
            camp.index += 1;
            if kind == crate::level::CampaignKind::Arcade {
                if let Some(prog) = self.progress.as_deref_mut() {
                    prog.set_arcade_level(camp.index);
                }
                if crate::level::arcade_has_flight_before(camp.index)
                    && let Some(flight) = self.flight.as_deref_mut()
                {
                    flight.is_due = true;
                    return;
                }
            }
            fail.restart = true;
            return;
        }
        let old = camp.territory();
        if let (Some(journey), Some(progress)) =
            (self.journey.as_deref_mut(), self.progress.as_deref())
            && journey.is_on
        {
            let Some(mission) = next_mission(old, progress) else {
                journey.freed = Some(old);
                if let Some(screen) = self.screen.as_deref_mut() {
                    *screen = GameScreen::Map;
                }
                return;
            };
            camp.index = mission;
        } else {
            camp.advance();
        }
        if let Some(flight) = self.flight.as_deref_mut() {
            flight.is_due = camp.territory() != old;
        }
        if let Some(ms) = self.menu_state.as_deref_mut() {
            ms.selected_mission = camp.index;
        }
        fail.restart = true;
    }
}
