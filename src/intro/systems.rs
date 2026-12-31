//! Runtime systems stepping truck, helicopter, portal, and instant level-start intros.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::{local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::Sfx;
use crate::cars::throw_ashes_car;
use crate::coop::PlayerSlot;
use crate::doodads::DoodadSprites;
use crate::enter_portal::EnterPortal;
use crate::extraction::ExtractionState;
use crate::helicopter::{
    BODY_RADIUS, FALL, MIDDLE, SMOKE_PAUSE, crash_dig_radius, explode_crash_fx,
};
use crate::hell_air::smoulder;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, ActiveBroDef, EnemyExplosion, Player, PlayerBubble, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, START_SAFE, WreckBlast,
};
use crate::terrain::{
    OneWayPlatform, OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth, blast_ground,
    cells_in_circle,
};
use crate::vehicles::hero_truck::{HeroTruck, truck_platforms};
use crate::vfx::{CameraShake, VfxEvent, next_unit};
use crate::weather::Weather;

use super::{
    ASH, AtOnce, HELI_FRAME_H, HELI_FRAME_W, HELI_ROTOR_H, HELI_ROTOR_TIME, HELI_ROTOR_W,
    HELI_TAIL_SPIN, HeliDropPhase, IntroHeli, IntroHeliLadder, IntroHeliTailRotor,
    IntroHeliTopRotor, IntroSwipe, MAX_DT,
};

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_intro(
    time: Res<Time>,
    mut commands: Commands,
    mut images: Option<ResMut<Assets<Image>>>,
    platforms: Option<ResMut<OneWayPlatforms>>,
    mut laid: Local<Vec<OneWayPlatform>>,
    cutscene: Option<Res<crate::cutscene::CutsceneState>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut swipes: Query<
        (Entity, &mut IntroSwipe, &mut Transform),
        (Without<HeroTruck>, Without<Player>),
    >,
    mut set: ParamSet<(
        Query<&mut HeroTruck>,
        Query<(
            Option<&PlayerSlot>,
            &mut PlayerIntro,
            &mut Player,
            &mut Transform,
            &mut Visibility,
            Option<&mut PlayerLife>,
        )>,
        Query<&mut PlayerBubble>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) {
        return;
    }
    let t = time.delta_secs().clamp(0.0, MAX_DT);

    // Step horizontal black jagged wipe (`Fader.FadeHorizontalSwipe`).
    for (ent, mut sw, mut tf) in &mut swipes {
        sw.timer += t;
        tf.translation.x += 1450.0 * t;
        if sw.timer >= 0.48 {
            commands.entity(ent).try_despawn();
        }
    }

    let mut release = None;
    let spawn_fx;
    {
        let mut truck_q = set.p0();
        let Ok(mut truck) = truck_q.single_mut() else {
            return;
        };
        if let Some(mut platforms) = platforms {
            platforms.lay(&mut laid, truck_platforms(truck.feet));
        }
        spawn_fx = !std::mem::replace(&mut truck.fx_spawned, true);
        if !truck.is_driving && !std::mem::replace(&mut truck.has_released, true) {
            release = Some(truck.feet);
        }
    }

    if spawn_fx && let (Ok(cam), Some(imgs)) = (cam_q.single(), images.as_deref_mut()) {
        let white = imgs.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false));
        let root = local_assets_dir();
        let swipe_img = read_rgba_file(&root.join("props/swipe_horizontal.rgba"))
            .ok()
            .map(|(w, h, px)| imgs.add(rgba_to_image(w, h, px, false)));
        commands.entity(cam).with_children(|p| {
            // Original `Fader.FadeHorizontalSwipe` jagged black curtain sweeping right!
            // `BlackTriangleSwipeHorizontal` has solid black on the left and jagged
            // teeth on the right, so `flip_x: true` puts the teeth on the leading
            // left edge and joins the solid right half seamlessly into the curtain.
            if let Some(sw) = swipe_img {
                p.spawn((
                    Sprite {
                        image: sw,
                        flip_x: true,
                        custom_size: Some(Vec2::new(84.0, 320.0)),
                        ..default()
                    },
                    Transform::from_xyz(-230.0, 0.0, 566.0),
                    IntroSwipe { timer: 0.0 },
                ));
                p.spawn((
                    Sprite {
                        image: white.clone(),
                        color: Color::BLACK,
                        custom_size: Some(Vec2::new(560.0, 320.0)),
                        ..default()
                    },
                    Transform::from_xyz(80.0, 0.0, 565.0),
                    IntroSwipe { timer: 0.0 },
                ));
            }
        });
    }

    if let Some(truck) = release {
        let bump = next_unit(&mut time.elapsed().subsec_nanos()) * 70.0;
        let custom_spawn = std::env::var("BF_SPAWN_AT").ok().and_then(|s| {
            let (sx, sy) = s.split_once(',')?;
            Some((
                sx.trim().parse::<f32>().ok()?,
                sy.trim().parse::<f32>().ok()?,
            ))
        });
        for (slot, mut intro, mut player, mut tf, mut vis, life) in &mut set.p1() {
            if !intro.pending {
                continue;
            }
            let idx = slot.copied().unwrap_or(PlayerSlot::P1).0 as f32;
            intro.pending = false;
            if let Some(mut life) = life {
                life.invuln = START_SAFE;
            }
            if let Some((sx, sy)) = custom_spawn {
                player.vel = Vec2::ZERO;
                tf.translation.x = sx + idx * 14.0;
                tf.translation.y = sy + SPRITE_OFFSET_Y;
            } else {
                player.vel = Vec2::new(60.0 + idx * 22.0, 360.0 + bump + idx * 15.0);
                // The truck may have fallen out of the level.
                let y = if truck.y < 0.0 { 64.0 } else { truck.y + 24.0 };
                tf.translation.x = truck.x + 16.0 - idx * 8.0;
                tf.translation.y = y + SPRITE_OFFSET_Y;
            }
            if truck.y >= 0.0 {
                player.spawn = truck + Vec2::new(32.0 + idx * 10.0, 16.0);
            }
            player.grounded = false;
            player.ducking = false;
            player.on_ladder = false;
            player.wall_dir = 0;
            player.action = Action::Air;
            player.facing = 1.0;
            *vis = Visibility::Inherited;
        }
        for mut bubble in &mut set.p2() {
            *bubble = PlayerBubble::default();
            bubble.show();
        }
    }
}

#[derive(SystemParam)]
pub struct IntroFx<'w> {
    pub images: Option<ResMut<'w, Assets<Image>>>,
    pub cutscene: Option<Res<'w, crate::cutscene::CutsceneState>>,
    pub weather: Option<ResMut<'w, Weather>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub bro: Option<Res<'w, ActiveBroDef>>,
    pub sprites: Option<Res<'w, DoodadSprites>>,
    pub end: Option<ResMut<'w, ExtractionState>>,
    pub grid: Option<ResMut<'w, TerrainGrid>>,
    pub terrain_hp: Option<ResMut<'w, TerrainHealth>>,
    pub dirty: Option<ResMut<'w, TerrainDirty>>,
    pub wrecks: Option<ResMut<'w, Messages<WreckBlast>>>,
    pub enemy_booms: Option<ResMut<'w, Messages<EnemyExplosion>>>,
    pub shake: Option<ResMut<'w, CameraShake>>,
}

/// Steps `HeroSpawnMode::Helicopter` (`IntroHeli`) and `HeroSpawnMode::Portal`
/// (`EnterPortal`) intro sequences alongside `update_intro`.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_heli_and_portal_intro(
    time: Res<Time>,
    mut commands: Commands,
    mut fx: IntroFx,
    mut rng: Local<u32>,
    mut layer: Local<u32>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut heli_q: Query<
        (Entity, &mut IntroHeli, &mut Transform, &mut Sprite),
        (
            Without<IntroHeliTopRotor>,
            Without<IntroHeliTailRotor>,
            Without<IntroHeliLadder>,
            Without<Player>,
        ),
    >,
    mut top_rotor_q: Query<
        (&mut Sprite, &mut Visibility),
        (
            With<IntroHeliTopRotor>,
            Without<IntroHeli>,
            Without<IntroHeliTailRotor>,
            Without<IntroHeliLadder>,
            Without<Player>,
        ),
    >,
    mut tail_rotor_q: Query<
        (&mut Transform, &mut Visibility),
        (
            With<IntroHeliTailRotor>,
            Without<IntroHeli>,
            Without<IntroHeliTopRotor>,
            Without<IntroHeliLadder>,
            Without<Player>,
        ),
    >,
    mut ladder_q: Query<
        &mut Visibility,
        (
            With<IntroHeliLadder>,
            Without<IntroHeli>,
            Without<IntroHeliTopRotor>,
            Without<IntroHeliTailRotor>,
            Without<Player>,
        ),
    >,
    mut portal_q: Query<
        (Entity, &mut EnterPortal, &Transform),
        (
            Without<IntroHeli>,
            Without<IntroHeliTailRotor>,
            Without<Player>,
        ),
    >,
    at_once_q: Query<(Entity, &AtOnce)>,
    mut player_q: Query<(
        Option<&PlayerSlot>,
        &mut PlayerIntro,
        &mut Player,
        &mut Transform,
        &mut Visibility,
        Option<&mut PlayerLife>,
    )>,
    mut bubble_q: Query<&mut PlayerBubble>,
) {
    if fx.cutscene.as_deref().is_some_and(|c| c.active) {
        return;
    }
    let t = time.delta_secs().clamp(0.0, MAX_DT);

    let mut spawn_fx = false;
    let mut release: Option<(Vec2, Vec2)> = None;

    // --- Helicopter Drop-Off (`Helicopter.cs` DropOffHeliInstance) ---
    for (ent, mut heli, mut tf, mut body_sp) in &mut heli_q {
        if !heli.fx_spawned {
            heli.fx_spawned = true;
            spawn_fx = true;
            if let Some(end) = fx.end.as_deref_mut() {
                end.flights += 1;
            }
        }
        if heli.health <= 0 && heli.phase != HeliDropPhase::Crashing {
            heli.phase = HeliDropPhase::Crashing;
            heli.spin_frame = 0;
            heli.frame_time = 0.0;
            heli.smoke = 0.0;
            heli.vel.x *= 0.4;
            heli.vel.y = heli.vel.y.min(20.0);
            if !heli.released {
                heli.released = true;
                let drop_pos = Vec2::new(heli.pos.x + 8.0, heli.pos.y - 12.0);
                release = Some((drop_pos, Vec2::new(heli.vel.x, 75.0)));
            }
            for (_, mut vis) in &mut top_rotor_q {
                *vis = Visibility::Hidden;
            }
            for (_, mut vis) in &mut tail_rotor_q {
                *vis = Visibility::Hidden;
            }
            for mut vis in &mut ladder_q {
                *vis = Visibility::Hidden;
            }
        }
        if heli.phase != HeliDropPhase::Crashing {
            heli.rotor_time += t;
            let rotor_frame = ((heli.rotor_time / HELI_ROTOR_TIME) as usize) % 4;
            for (mut sp, _) in &mut top_rotor_q {
                sp.rect = Some(Rect::new(
                    rotor_frame as f32 * HELI_ROTOR_W,
                    0.0,
                    (rotor_frame + 1) as f32 * HELI_ROTOR_W,
                    HELI_ROTOR_H,
                ));
            }
            for (mut rtf, _) in &mut tail_rotor_q {
                rtf.rotate_z(-HELI_TAIL_SPIN * t);
            }
        }

        match heli.phase {
            HeliDropPhase::Approaching => {
                let to_target = heli.target - heli.pos;
                let dist = to_target.length();
                let desired = to_target * 4.2;
                let k = (t * 6.5).min(1.0);
                let cur_vel = heli.vel;
                heli.vel = cur_vel + (desired - cur_vel) * k;
                let v = heli.vel;
                heli.pos += v * t;
                tf.rotation = Quat::from_rotation_z((-v.x * 0.00055).clamp(-0.14, 0.14));
                if dist <= 14.0 {
                    heli.phase = HeliDropPhase::Hovering;
                    heli.timer = 0.18;
                }
            }
            HeliDropPhase::Hovering => {
                heli.timer -= t;
                let bob = (heli.rotor_time * 7.0).sin() * 2.5;
                heli.vel *= (1.0 - t * 8.0).max(0.0);
                let v = heli.vel;
                heli.pos += v * t;
                tf.rotation = Quat::from_rotation_z(0.0);
                tf.translation.y = heli.pos.y + 34.0 + bob;
                if heli.timer <= 0.0 {
                    if !heli.released {
                        heli.released = true;
                        let drop_pos = Vec2::new(heli.pos.x + 8.0, heli.pos.y - 38.0);
                        release = Some((drop_pos, Vec2::new(v.x + 35.0, 75.0)));
                    }
                    heli.phase = HeliDropPhase::Departing;
                    heli.timer = 0.0;
                }
            }
            HeliDropPhase::Departing => {
                heli.timer += t;
                heli.vel.x += 175.0 * t;
                heli.vel.y += 220.0 * t;
                let v = heli.vel;
                heli.pos += v * t;
                tf.rotation = Quat::from_rotation_z(-0.11);
                if heli.pos.distance(heli.target) > 420.0 || heli.timer > 3.5 {
                    commands.entity(ent).try_despawn();
                    continue;
                }
            }
            HeliDropPhase::Crashing => {
                heli.frame_time += t;
                while heli.frame_time >= 0.066 {
                    heli.frame_time -= 0.066;
                    heli.spin_frame = (heli.spin_frame + 1) % 12;
                }
                body_sp.rect = Some(Rect::new(
                    heli.spin_frame as f32 * HELI_FRAME_W,
                    0.0,
                    (heli.spin_frame + 1) as f32 * HELI_FRAME_W,
                    HELI_FRAME_H,
                ));
                heli.vel.y -= FALL * t;
                let v = heli.vel;
                heli.pos += v * t;
                tf.rotation = Quat::from_rotation_z(0.0);
                heli.smoke += t;
                if heli.smoke > SMOKE_PAUSE
                    && let Some(sprites) = fx.sprites.as_deref()
                {
                    heli.smoke -= SMOKE_PAUSE;
                    smoulder(&mut commands, sprites, heli.pos, &mut rng, &mut layer);
                }
                let hit_ground = fx.grid.as_deref().is_some_and(|g| {
                    !cells_in_circle(g, heli.pos + MIDDLE, BODY_RADIUS).is_empty()
                });
                if hit_ground || heli.pos.y < -TILE * 3.0 {
                    if let (Some(grid), Some(hp)) =
                        (fx.grid.as_deref_mut(), fx.terrain_hp.as_deref_mut())
                    {
                        let (dig, dmg) = crash_dig_radius();
                        if !blast_ground(grid, hp, heli.pos + MIDDLE, dig, dmg).is_empty()
                            && let Some(d) = fx.dirty.as_deref_mut()
                        {
                            d.0 = true;
                        }
                    }
                    explode_crash_fx(
                        &mut fx.wrecks,
                        &mut fx.enemy_booms,
                        &mut fx.vfx,
                        &mut fx.sfx,
                        &mut fx.shake,
                        heli.pos,
                    );
                    commands.entity(ent).try_despawn();
                    continue;
                }
            }
        }
        tf.translation.x = heli.pos.x;
        if heli.phase != HeliDropPhase::Hovering {
            tf.translation.y = heli.pos.y + 34.0;
        }
    }

    for (ent, mut portal, tf) in &mut portal_q {
        spawn_fx |= !std::mem::replace(&mut portal.fx_spawned, true);
        if portal.run(t, fx.weather.as_deref_mut(), &mut fx.sfx) {
            let place = tf.translation.truncate();
            let bump = next_unit(&mut time.elapsed().subsec_nanos()) * 70.0;
            release = Some((place, Vec2::new(60.0, 360.0 + bump)));
            if fx.bro.as_deref().is_some_and(|bro| bro.0.id == ASH) {
                throw_ashes_car(&mut commands, fx.sprites.as_deref(), place);
            }
        }
        if portal.is_gone() {
            commands.entity(ent).try_despawn();
        }
    }

    for (ent, place) in &at_once_q {
        release = Some((place.0, Vec2::ZERO));
        commands.entity(ent).despawn();
    }

    if spawn_fx && let (Ok(cam), Some(imgs)) = (cam_q.single(), fx.images.as_deref_mut()) {
        let white = imgs.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false));
        let root = local_assets_dir();
        let swipe_img = read_rgba_file(&root.join("props/swipe_horizontal.rgba"))
            .ok()
            .map(|(w, h, px)| imgs.add(rgba_to_image(w, h, px, false)));
        commands.entity(cam).with_children(|p| {
            if let Some(sw) = swipe_img {
                p.spawn((
                    Sprite {
                        image: sw,
                        flip_x: true,
                        custom_size: Some(Vec2::new(84.0, 320.0)),
                        ..default()
                    },
                    Transform::from_xyz(-230.0, 0.0, 566.0),
                    IntroSwipe { timer: 0.0 },
                ));
                p.spawn((
                    Sprite {
                        image: white.clone(),
                        color: Color::BLACK,
                        custom_size: Some(Vec2::new(560.0, 320.0)),
                        ..default()
                    },
                    Transform::from_xyz(80.0, 0.0, 565.0),
                    IntroSwipe { timer: 0.0 },
                ));
            }
        });
    }

    if let Some((rpos, rvel)) = release {
        let custom_spawn = std::env::var("BF_SPAWN_AT").ok().and_then(|s| {
            let (sx, sy) = s.split_once(',')?;
            Some((
                sx.trim().parse::<f32>().ok()?,
                sy.trim().parse::<f32>().ok()?,
            ))
        });
        for (slot, mut intro, mut player, mut tf, mut vis, life) in &mut player_q {
            if !intro.pending {
                continue;
            }
            let idx = slot.copied().unwrap_or(PlayerSlot::P1).0 as f32;
            intro.pending = false;
            if let Some(mut life) = life {
                life.invuln = START_SAFE;
            }
            if let Some((sx, sy)) = custom_spawn {
                player.vel = Vec2::ZERO;
                tf.translation.x = sx + idx * 14.0;
                tf.translation.y = sy + SPRITE_OFFSET_Y;
            } else {
                player.vel = rvel + Vec2::new(idx * 18.0, idx * 12.0);
                tf.translation.x = rpos.x + idx * 10.0;
                tf.translation.y = rpos.y + SPRITE_OFFSET_Y;
            }
            player.grounded = false;
            player.ducking = false;
            player.on_ladder = false;
            player.wall_dir = 0;
            player.action = Action::Air;
            player.facing = 1.0;
            *vis = Visibility::Inherited;
        }
        for mut bubble in &mut bubble_q {
            *bubble = PlayerBubble::default();
            bubble.show();
        }
    }
}
