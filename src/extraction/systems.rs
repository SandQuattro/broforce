//! Extraction lifecycle systems: debug trigger, end-of-level explosion chain
//! (`blow_up_level`), extraction state machine (`update_extraction`), and
//! level exit / fade transition (`leave_level`).

use bevy::prelude::*;

use crate::assets::HudSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopInputs, CoopRoster, MAX_LOCAL_PLAYERS};
use crate::flow::MissionFail;
use crate::hanging::cell_of;
use crate::helicopter::Helicopter;
use crate::input::PlayerInput;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{BroUnlocks, Explosion, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::triggers::{HIDDEN_EXPLOSIVES, LevelCue, view_half};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

use super::overlay::spawn_victory_overlay;
use super::*;

/// Optional offscreen verification hook: `BF_EXTRACT=1` calls the helicopter to the
/// last checkpoint of the first level; `BF_EXTRACT=2` holds the hero at its ladder until
/// he takes it; `BF_EXTRACT=demo` also seeds representative kill/rescue/time stats.
pub fn debug_trigger_extraction(
    mut extraction: ResMut<ExtractionState>,
    mut stats: Option<ResMut<crate::menu::MissionStats>>,
    helicopters: Query<&Transform, (With<Helicopter>, Without<Player>)>,
    mut heroes: Query<&mut Transform, With<Player>>,
    mut done: Local<bool>,
) {
    let Ok(mode) = std::env::var("BF_EXTRACT") else {
        return;
    };
    let mode = mode.trim();
    if !std::mem::replace(&mut *done, true) {
        extraction.call(Vec2::new(49.0 * TILE, 27.0 * TILE));
        if mode == "demo"
            && let Some(st) = stats.as_deref_mut()
        {
            st.kills = 14;
            st.satan_killed = true;
            st.rescues = 2;
            st.elapsed = 83.47;
        }
    }
    if mode != "1"
        && extraction.phase == ExtractionPhase::Called
        && let Some(heli) = helicopters.iter().next()
    {
        let feet = heli.translation.truncate() - Vec2::Y * 40.0;
        for mut hero in &mut heroes {
            hero.translation.x = feet.x;
            hero.translation.y = feet.y + SPRITE_OFFSET_Y;
        }
    }
}

/// `Map.DoLevelEndExplosions` with its `HiddenExplosives`.
#[allow(clippy::too_many_arguments)]
pub fn blow_up_level(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    end: Res<ExtractionState>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut booms: MessageWriter<Explosion>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut wait: Local<f32>,
    mut rng: Local<u32>,
) {
    let Some(view) = cameras.iter().next().filter(|_| end.blows_up) else {
        return;
    };
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = 0.1 + 0.3 * next_unit(&mut rng);
    let mut any = || {
        let share = Vec2::new(next_unit(&mut rng), next_unit(&mut rng)) * 2.8 - 1.4;
        view.translation.truncate() + share * view_half(view)
    };
    let burns = |at: &Vec2| {
        let (col, row) = (cell_of(at.x), cell_of(at.y));
        let is_inside = grid.cells.get(row as usize).is_some_and(|cells| {
            // A negative number becomes a great one.
            (col as usize) < cells.len()
        });
        is_inside
            && (grid.is_solid(col, row)
                || grid.is_solid(col, row - 2)
                || grid.is_ladder(col, row)
                || grid.back_raw(col, row) != 0)
    };
    if let Some(pos) = (0..50).map(|_| any()).find(burns) {
        booms.write(Explosion {
            pos,
            radius: 58.0,
            damage: 20,
            units: HIDDEN_EXPLOSIVES,
            ..default()
        });
        let plumes = VfxEvent::Plumes {
            pos,
            count: 3 + (next_unit(&mut rng) * 2.0) as u8,
            speed: 450.0,
        };
        emit_vfx(&mut vfx, plumes);
    }
}

/// The end of a level and its `"AREA LIBERATED"` victory screen.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_extraction(
    mut commands: Commands,
    time: Res<Time>,
    (input, coop_inputs, roster): (
        Option<Res<PlayerInput>>,
        Option<Res<CoopInputs<PlayerInput>>>,
        Option<Res<CoopRoster>>,
    ),
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut menu: ExtractionMenu,
    sprites: Option<Res<ExtractionSprites>>,
    hud: Option<Res<HudSprites>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut extraction: ResMut<ExtractionState>,
    (versus, mut net): (
        Option<Res<crate::versus::VersusState>>,
        Option<ResMut<crate::net::NetSession>>,
    ),
    mut fail: ResMut<MissionFail>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut lives: Query<&mut PlayerLife>,
) {
    if fail.active {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    if extraction.shield > 0.0 {
        for mut life in &mut lives {
            life.invuln = life.invuln.max(extraction.shield);
        }
        extraction.shield = 0.0;
    }
    if let Some(left) = &mut extraction.ends_in {
        *left -= dt;
        if *left <= 0.0 && !extraction.is_over() {
            extraction.phase = ExtractionPhase::Won;
            extraction.timer = 0.0;
        }
    }
    if !extraction.is_over() {
        return;
    }
    extraction.timer += dt;
    if let Some(wreck) = &mut extraction.wreck {
        wreck.y += WRECK_VIEW_SPEED * dt;
    }
    // In Versus / Race modes, `ScoreScreen` owns round completion instead of the
    // Campaign `"AREA LIBERATED"` screen (`GameModeController.DetermineLevelOutcome`).
    if versus.is_some_and(|v| v.is_active()) {
        return;
    }

    // Spawn the `"AREA LIBERATED"` victory screen.
    if !extraction.overlay_spawned && extraction.timer >= BANNER_DELAY {
        extraction.overlay_spawned = true;
        emit_sfx(&mut sfx, Sfx::AnnouncerCelebration);
        let is_world_map = menu
            .campaign_kind
            .as_deref()
            .copied()
            .unwrap_or(crate::level::CampaignKind::WorldMap)
            == crate::level::CampaignKind::WorldMap;
        if is_world_map
            && let (Some(prog), Some(camp)) =
                (menu.progress.as_deref_mut(), menu.campaign.as_deref())
        {
            prog.mark_completed(camp.index);
        }
        if let (Some(sprites), Ok(cam)) = (sprites.as_deref(), cam_q.single()) {
            let white = hud.as_deref().map(|h| h.white.clone()).unwrap_or_else(|| {
                images
                    .as_deref_mut()
                    .map(|imgs| imgs.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false)))
                    .unwrap_or_default()
            });
            let next_avatar = menu
                .unlocks
                .as_deref()
                .and_then(BroUnlocks::next_unlock_progress)
                .and_then(|(bro_id, _, _, _)| {
                    let path = local_assets_dir().join(format!("props/avatar_{bro_id}.rgba"));
                    let (w, h, px) = read_rgba_file(&path).ok()?;
                    images
                        .as_deref_mut()
                        .map(|imgs| imgs.add(rgba_to_image(w, h, px, false)))
                })
                .or_else(|| hud.as_deref().map(|h| h.avatar.clone()));
            let stats = menu.stats.as_deref().copied().unwrap_or_default();
            let mut joined_mask = [false; MAX_LOCAL_PLAYERS];
            if let Some(r) = roster.as_deref() {
                for (i, m) in joined_mask.iter_mut().enumerate() {
                    *m = r.is_joined(i as u8);
                }
            } else {
                joined_mask[0] = true;
            }
            spawn_victory_overlay(
                &mut commands,
                cam,
                sprites,
                white,
                next_avatar,
                stats,
                menu.unlocks.as_deref(),
                joined_mask,
            );
        }
    }

    if net.as_deref().is_some_and(|n| n.is_client()) {
        return;
    }
    let to_menu = extraction.timer >= VICTORY_SKIP_DELAY
        && keys
            .as_deref()
            .is_some_and(|k| k.just_pressed(KeyCode::Escape));
    let joined_count = roster.as_deref().map_or(1, CoopRoster::joined_count);
    let enter_all = keys
        .as_deref()
        .is_some_and(|k| k.just_pressed(KeyCode::Enter));
    let skip = if extraction.timer < VICTORY_SKIP_DELAY {
        false
    } else if joined_count <= 1 {
        input.as_deref().is_some_and(|i| {
            i.jump_button_just_pressed || i.fire_just_pressed || i.respawn_just_pressed
        }) || enter_all
    } else {
        // `LevelOverScreen.cs:195-260`: each joined co-op player raises their
        // `PlayerReadyFlag[slot]` by pressing Fire/Jump; once every joined
        // player is ready (or `Enter` is pressed), advance to the next screen.
        let mut all_ready = true;
        for (slot, ready_flag) in extraction.ready_players.iter_mut().enumerate() {
            if !roster.as_deref().is_some_and(|r| r.is_joined(slot as u8)) {
                continue;
            }
            let pressed = if slot == 0 {
                input.as_deref().is_some_and(|i| {
                    i.fire_just_pressed || i.jump_button_just_pressed || i.respawn_just_pressed
                }) || enter_all
            } else {
                coop_inputs.as_deref().is_some_and(|c| {
                    let ci = c.get(slot as u8);
                    ci.fire_just_pressed || ci.jump_button_just_pressed || ci.respawn_just_pressed
                }) || enter_all
            };
            if pressed && !*ready_flag {
                *ready_flag = true;
                emit_sfx(&mut sfx, Sfx::TargetLock);
            }
            all_ready &= *ready_flag;
        }
        all_ready
    };
    if to_menu {
        if let Some(n) = net.as_deref_mut()
            && n.is_online()
        {
            n.stop();
        }
        if let Some(sc) = menu.screen.as_deref_mut() {
            *sc = crate::menu::GameScreen::MainMenu;
        }
        fail.restart = true;
    } else if extraction.timer >= VICTORY_AUTO_RESTART || skip {
        menu.go_on(&mut fail);
    }
}

/// `Fader`: black screen overlay progress (`alpha`) and current mode.
#[derive(Component)]
pub struct LevelFade {
    alpha: f32,
    mode: FadeMode,
}

#[derive(Clone, Copy, PartialEq)]
enum FadeMode {
    /// `Fader.FadeSolid(2f)`: fades to black at 2.0/s, then exits silently.
    Leave,
    /// `Fader.FadeToBlack(duration)`: fades 0 -> 1 over `duration` s and holds black.
    ToBlack { duration: f32 },
    /// `Fader.FadeFromBlack(duration)`: fades 1 -> 0 over `duration` s and despawns.
    FromBlack { duration: f32 },
}

fn finish_level_silently(menu: &mut ExtractionMenu, fail: &mut MissionFail) {
    let is_world_map = menu
        .campaign_kind
        .as_deref()
        .copied()
        .unwrap_or(crate::level::CampaignKind::WorldMap)
        == crate::level::CampaignKind::WorldMap;
    let is_white_house = is_world_map
        && menu
            .campaign
            .as_deref()
            .is_some_and(|c| c.territory() == crate::level::Territory::WhiteHouse);
    if is_world_map
        && let (Some(progress), Some(campaign)) =
            (menu.progress.as_deref_mut(), menu.campaign.as_deref())
    {
        progress.mark_completed(campaign.index);
        if is_white_house
            && let Some(journey) = menu.journey.as_deref_mut()
            && journey.is_on
        {
            journey.freed = Some(campaign.territory());
        }
    }
    fail.active = false;
    if is_white_house && let Some(credits) = menu.credits.as_deref_mut() {
        credits.is_due = true;
        return;
    }
    menu.go_on(fail);
}

/// `LevelEventActionType.GoToLevelSilent (6)`, `LevelEndSuccessSilent (7)`,
/// `FadeFromBlack (26)`, and `FadeToBlack (27)`.
pub fn leave_level(
    time: Res<Time>,
    mut commands: Commands,
    mut cues: MessageReader<LevelCue>,
    mut menu: ExtractionMenu,
    mut fail: ResMut<MissionFail>,
    camera: Query<Entity, With<ParallaxCamera>>,
    mut fades: Query<(Entity, &mut LevelFade, &mut Sprite)>,
) {
    let mut next_mode: Option<(FadeMode, Option<f32>)> = None;
    let mut finish_now = false;
    for cue in cues.read() {
        match cue.kind {
            // `GoToLevelSilent`: fade solid at 2.0/s and advance silently.
            6 => next_mode = Some((FadeMode::Leave, None)),
            // `LevelEndSuccessSilent`: instant completion when `transitionInstantly`
            // is set (`arg != 0`), otherwise fade solid at 2.0/s and advance silently.
            7 => {
                if cue.arg != 0 {
                    finish_now = true;
                } else {
                    next_mode = Some((FadeMode::Leave, None));
                }
            }
            // `FadeFromBlack`: `arg` is duration in ms (`info.value1 * 1000`).
            26 => {
                let duration = (cue.arg.max(0) as f32) / 1000.0;
                next_mode = Some((FadeMode::FromBlack { duration }, Some(1.0)));
            }
            // `FadeToBlack`: `arg` is duration in ms (`info.value1 * 1000`).
            27 => {
                let duration = (cue.arg.max(0) as f32) / 1000.0;
                let start = if duration <= 0.0 { 1.0 } else { 0.0 };
                next_mode = Some((FadeMode::ToBlack { duration }, Some(start)));
            }
            // `SilentlyFinishWorldMapCampaign (28)`: `WorldMapProgressController.FinishCampaign`
            // marks the current campaign mission/territory liberated without leaving the scene
            // (so the White House ending cutscene can play first).
            28 => {
                if let (Some(progress), Some(campaign)) =
                    (menu.progress.as_deref_mut(), menu.campaign.as_deref())
                {
                    progress.mark_completed(campaign.index);
                    if let Some(journey) = menu.journey.as_deref_mut()
                        && journey.is_on
                    {
                        journey.freed = Some(campaign.territory());
                    }
                }
            }
            _ => {}
        }
    }
    if finish_now {
        finish_level_silently(&mut menu, &mut fail);
        return;
    }

    let Ok((entity, mut fade, mut black)) = fades.single_mut() else {
        if let Some((mode, start_alpha)) = next_mode
            && let Ok(camera) = camera.single()
        {
            let alpha = start_alpha.unwrap_or(0.0);
            commands.spawn((
                LevelFade { alpha, mode },
                Sprite::from_color(Color::BLACK.with_alpha(alpha), Vec2::new(800.0, 600.0)),
                // Above world/HUD/letterbox (560.0) and below cutscenes (573.9).
                Transform::from_xyz(0.0, 0.0, 565.0),
                ChildOf(camera),
            ));
        }
        return;
    };
    if let Some((mode, start_alpha)) = next_mode {
        fade.mode = mode;
        if let Some(alpha) = start_alpha {
            fade.alpha = alpha;
        }
    }

    let dt = time.delta_secs();
    match fade.mode {
        FadeMode::Leave => {
            // `Fader.FadeSolid(2f)`.
            fade.alpha += 2.0 * dt;
            black.color = Color::BLACK.with_alpha(fade.alpha.min(1.0));
            if fade.alpha >= 1.0 {
                finish_level_silently(&mut menu, &mut fail);
            }
        }
        FadeMode::ToBlack { duration } => {
            if duration > 0.0 {
                fade.alpha = (fade.alpha + dt / duration).min(1.0);
            } else {
                fade.alpha = 1.0;
            }
            black.color = Color::BLACK.with_alpha(fade.alpha);
        }
        FadeMode::FromBlack { duration } => {
            if duration > 0.0 {
                fade.alpha = (fade.alpha - dt / duration).max(0.0);
            } else {
                fade.alpha = 0.0;
            }
            black.color = Color::BLACK.with_alpha(fade.alpha);
            if fade.alpha <= 0.0 {
                commands.entity(entity).despawn();
            }
        }
    }
}
