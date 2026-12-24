//! Bottom-left player HUD from `PlayerHUDPrefab` on the original UI camera.
//!
//! The original HUD lives on a separate `UICamera` with orthographicSize 128
//! while the gameplay camera has orthographicSize ~130.052 (454 units across
//! at 1728x990). UI world coordinates therefore render ~1.6% larger than
//! gameplay world units; `K` converts the runtime layout into our camera-child
//! coordinates.

use bevy::prelude::*;

use crate::assets::HudSprites;
use crate::doodads::Cage;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::player::{Player, PlayerLife, PlayerMelee};

#[derive(Component)]
pub struct HudAvatar;

/// A `GrenadeIcon1..6` pip slot; hidden when `idx >= special_ammo`.
#[derive(Component)]
pub struct HudGrenadePip(pub usize);

#[derive(Component)]
pub struct HudLivesText;

/// Off-screen `+1` rescue cage edge indicator (`HuD_savelife+1` + circle).
#[derive(Component)]
pub struct HudRescueIndicator;

#[derive(Component)]
pub struct HudRescueArrow;

/// Gameplay half-height / original `UICamera` orthographicSize (128).
const K: f32 = 130.052_08 / 128.0;

pub fn spawn_hud(
    commands: &mut Commands,
    camera: Entity,
    sprites: &HudSprites,
    special_ammo: usize,
) {
    commands.entity(camera).with_children(|parent| {
        // Portrait (avatar_rambo frame 0): SpriteSM centre is
        // (-207.42, -96) relative to the UI camera centre, 32.1x64.1.
        parent.spawn((
            Sprite {
                image: sprites.avatar.clone(),
                custom_size: Some(Vec2::new(32.1, 64.1) * K),
                ..default()
            },
            // Portrait renders in front of the blue/black HUD backing.
            Transform::from_xyz(-207.42 * K, -96.0 * K, 506.0),
            HudAvatar,
        ));
        // Blue `Frame (1)` behind the black backing: 129x27, 1.5 border.
        parent.spawn((
            Sprite {
                image: sprites.white.clone(),
                color: Color::srgba(0.0, 0.5, 1.0, 1.0),
                custom_size: Some(Vec2::new(129.0, 27.0) * K),
                ..default()
            },
            Transform::from_xyz(-168.42 * K, -116.0 * K, 501.0),
        ));
        // `Player no name backing` (UI texture stretched): black 126x24.
        // Its bottom edge sits below the screen bottom like the original.
        parent.spawn((
            Sprite {
                image: sprites.white.clone(),
                color: Color::srgb(0.0, 0.0, 0.0),
                custom_size: Some(Vec2::new(126.0, 24.4) * K),
                ..default()
            },
            Transform::from_xyz(-168.42 * K, -116.2 * K, 502.0),
        ));
        // `BroBase.SetPlayerHUDAmmo` calls `PlayerHUD.SetGrenades(SpecialAmmo)`
        // (HUD has six pip slots; activate up to special_ammo of them).
        for i in 0..6 {
            parent.spawn((
                Sprite {
                    image: sprites.grenade.clone(),
                    custom_size: Some(Vec2::splat(16.0 * K)),
                    ..default()
                },
                Transform::from_xyz(
                    (-189.4 + i as f32 * 10.0) * K,
                    -112.1 * K,
                    503.0 + i as f32 * 0.1,
                ),
                HudGrenadePip(i),
                if i < special_ammo.min(6) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
            ));
        }
        // `Player2 text lives`: TextMesh "LIVES 1" (04B_11 at 8px = 40x5).
        parent.spawn((
            Sprite {
                image: sprites.lives[1].clone(),
                custom_size: Some(Vec2::new(40.0, 5.0) * K),
                ..default()
            },
            Transform::from_xyz(-175.5, -124.35, 504.0),
            HudLivesText,
        ));
        // Off-screen `+1` rescue cage indicator pinned to the screen edge.
        parent
            .spawn((
                Sprite {
                    image: sprites.rescue_circle.clone(),
                    custom_size: Some(Vec2::splat(20.0 * K)),
                    color: Color::srgb(0.15, 0.72, 1.0),
                    ..default()
                },
                Transform::from_xyz(VIEW_HALF_WIDTH - 18.0, 0.0, 508.0),
                Visibility::Hidden,
                HudRescueIndicator,
            ))
            .with_children(|badge| {
                badge.spawn((
                    Sprite {
                        image: sprites.rescue_plus1.clone(),
                        custom_size: Some(Vec2::splat(16.0 * K)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 0.5),
                ));
                badge.spawn((
                    Sprite {
                        image: sprites.rescue_arrow.clone(),
                        custom_size: Some(Vec2::splat(12.0 * K)),
                        ..default()
                    },
                    Transform::from_xyz(12.0 * K, 0.0, 0.4),
                    HudRescueArrow,
                ));
            });
    });
}

/// Keeps the six HUD ammo pips in sync with the active hero's remaining
/// `SpecialAmmo` (`PlayerHUD.SetGrenades`).
pub fn update_hud_pips(player: Query<&Player>, mut pips: Query<(&HudGrenadePip, &mut Visibility)>) {
    let Ok(player) = player.single() else {
        return;
    };
    for (pip, mut vis) in &mut pips {
        *vis = if pip.0 < player.special_ammo as usize {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Reactive HUD portrait mimicry (`PlayerHUD.ShowFace`):
/// - dead -> skull (`dead_avatar`, handled by `update_player_life`)
/// - firing (`gun_frame >= 2`) -> muzzle-lit grimace (`fire_avatar_2`)
/// - recoil / melee / special throw -> gritting teeth (`fire_avatar_1`)
/// - calm -> default portrait (`avatar`)
#[allow(clippy::type_complexity)]
pub fn update_hud_avatar(
    hud: Res<HudSprites>,
    buffs: Option<Res<crate::player::ActiveSpecialBuffs>>,
    player: Query<(&Player, Option<&PlayerLife>, Option<&PlayerMelee>)>,
    mut avatar_q: Query<&mut Sprite, With<HudAvatar>>,
) {
    let Ok((player, life, melee)) = player.single() else {
        return;
    };
    if life.is_some_and(|l| l.dead) {
        return;
    }
    let alt_active = buffs.is_some_and(|b| b.metal_timer > 0.0 || b.rampage_timer > 0.0);
    let desired = if alt_active && let Some(alt) = hud.alt_avatar.as_ref() {
        alt
    } else if player.gun_frame >= 2 {
        &hud.fire_avatar_2
    } else if player.gun_frame > 0 || player.using_special || melee.is_some_and(|m| m.timer > 0.0) {
        &hud.fire_avatar_1
    } else {
        &hud.avatar
    };
    for mut sprite in &mut avatar_q {
        if sprite.image != *desired {
            sprite.image = desired.clone();
        }
    }
}

/// Points the pulsing `+1` edge badge toward the nearest off-screen unbroken
/// hostage cage so players always spot rescue cages ahead or behind them.
#[allow(clippy::type_complexity)]
pub fn update_hud_rescue_indicator(
    time: Res<Time>,
    cam_q: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<Cage>,
            Without<HudRescueIndicator>,
            Without<HudRescueArrow>,
        ),
    >,
    cages_q: Query<
        (&Cage, &Transform),
        (
            Without<ParallaxCamera>,
            Without<HudRescueIndicator>,
            Without<HudRescueArrow>,
        ),
    >,
    mut ind_q: Query<
        (&mut Transform, &mut Visibility),
        (
            With<HudRescueIndicator>,
            Without<ParallaxCamera>,
            Without<Cage>,
            Without<HudRescueArrow>,
        ),
    >,
    mut arrow_q: Query<
        (&mut Transform, &mut Sprite),
        (
            With<HudRescueArrow>,
            Without<ParallaxCamera>,
            Without<Cage>,
            Without<HudRescueIndicator>,
        ),
    >,
) {
    let Ok(cam_tf) = cam_q.single() else {
        return;
    };
    let Ok((mut ind_tf, mut ind_vis)) = ind_q.single_mut() else {
        return;
    };
    let cam = cam_tf.translation.truncate();
    let edge_limit = VIEW_HALF_WIDTH - 14.0;
    let nearest = cages_q
        .iter()
        .filter(|(c, tf)| !c.broken && (tf.translation.x - cam.x).abs() > edge_limit)
        .min_by(|(_, a), (_, b)| {
            a.translation
                .truncate()
                .distance_squared(cam)
                .partial_cmp(&b.translation.truncate().distance_squared(cam))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    let Some((_, cage_tf)) = nearest else {
        *ind_vis = Visibility::Hidden;
        return;
    };
    let dx = cage_tf.translation.x - cam.x;
    let dy = cage_tf.translation.y - cam.y;
    let side = dx.signum();
    let pulse = 1.0 + 0.12 * (time.elapsed_secs() * 7.5).sin();
    *ind_vis = Visibility::Inherited;
    ind_tf.translation.x = side * (VIEW_HALF_WIDTH - 20.0);
    ind_tf.translation.y = dy.clamp(-92.0, 92.0);
    ind_tf.scale = Vec3::splat(pulse);
    if let Ok((mut arrow_tf, mut arrow_sprite)) = arrow_q.single_mut() {
        arrow_tf.translation.x = side * 12.0 * K;
        arrow_sprite.flip_x = side < 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::local_assets_dir;
    use crate::player::Action;

    #[test]
    fn hud_avatar_reacts_to_firing_melee_and_death() {
        let root = local_assets_dir();
        if !root.join("props/avatar_0_fire1.rgba").exists() {
            return;
        }
        let mut images = Assets::<Image>::default();
        let hud = HudSprites::load(&root, &mut images, &crate::assets::bro_defs::BROS[0]);
        let calm = hud.avatar.clone();
        let fire1 = hud.fire_avatar_1.clone();
        let fire2 = hud.fire_avatar_2.clone();
        let dead = hud.dead_avatar.clone();
        assert_ne!(calm, fire1);
        assert_ne!(fire1, fire2);

        let mut app = App::new();
        app.insert_resource(hud);
        let pe = app
            .world_mut()
            .spawn((
                Player {
                    spawn: Vec2::ZERO,
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::Idle,
                    frame: 0,
                    frame_counter: 0.0,
                    frame_rate: 0.0667,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
                PlayerLife::default(),
                PlayerMelee::default(),
            ))
            .id();
        let av = app
            .world_mut()
            .spawn((
                Sprite {
                    image: calm.clone(),
                    ..default()
                },
                HudAvatar,
            ))
            .id();
        app.add_systems(Update, update_hud_avatar);

        // Idle -> calm face.
        app.update();
        assert_eq!(app.world().get::<Sprite>(av).unwrap().image, calm);

        // Peak firing (`gun_frame = 3`) -> muzzle-lit grimace (`fire2`).
        app.world_mut().get_mut::<Player>(pe).unwrap().gun_frame = 3;
        app.update();
        assert_eq!(app.world().get::<Sprite>(av).unwrap().image, fire2);

        // Melee slash -> gritting teeth (`fire1`).
        app.world_mut().get_mut::<Player>(pe).unwrap().gun_frame = 0;
        app.world_mut().get_mut::<PlayerMelee>(pe).unwrap().timer = 0.15;
        app.update();
        assert_eq!(app.world().get::<Sprite>(av).unwrap().image, fire1);

        // Dead -> leaves skull avatar untouched.
        app.world_mut().get_mut::<PlayerLife>(pe).unwrap().dead = true;
        app.world_mut().get_mut::<Sprite>(av).unwrap().image = dead.clone();
        app.update();
        assert_eq!(app.world().get::<Sprite>(av).unwrap().image, dead);
    }

    #[test]
    fn hud_rescue_indicator_tracks_nearest_offscreen_cage_and_hides_when_visible() {
        let root = local_assets_dir();
        if !root.join("props/hud_savelife_plus1.rgba").exists() {
            return;
        }
        let mut images = Assets::<Image>::default();
        let hud = HudSprites::load(&root, &mut images, &crate::assets::bro_defs::BROS[0]);

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        let cam_e = app
            .world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(200.0, 168.0, 0.0)))
            .id();
        spawn_hud(&mut app.world_mut().commands(), cam_e, &hud, 6);
        let rescue_e = app.world_mut().spawn(()).id();
        let cage_e = app
            .world_mut()
            .spawn((
                Cage {
                    broken: false,
                    hobro: Some(rescue_e),
                    bubble: None,
                    falling: false,
                    vel_y: 0.0,
                },
                Transform::from_xyz(640.0, 200.0, 0.0),
            ))
            .id();
        app.add_systems(Update, update_hud_rescue_indicator);

        // Cage is far right (640 vs cam 200) -> visible on right screen edge.
        app.update();
        let (tf, vis) = app
            .world_mut()
            .query_filtered::<(&Transform, &Visibility), With<HudRescueIndicator>>()
            .single(app.world())
            .unwrap();
        assert_eq!(*vis, Visibility::Inherited);
        assert!(tf.translation.x > 180.0, "pinned to right edge");

        // Move camera onto the cage -> indicator hides.
        app.world_mut()
            .get_mut::<Transform>(cam_e)
            .unwrap()
            .translation
            .x = 640.0;
        app.update();
        let vis = app
            .world_mut()
            .query_filtered::<&Visibility, With<HudRescueIndicator>>()
            .single(app.world())
            .unwrap();
        assert_eq!(*vis, Visibility::Hidden);

        // Move camera past cage (cage now off-screen to the left) -> flips to left edge.
        app.world_mut()
            .get_mut::<Transform>(cam_e)
            .unwrap()
            .translation
            .x = 1000.0;
        app.update();
        let (tf, vis) = app
            .world_mut()
            .query_filtered::<(&Transform, &Visibility), With<HudRescueIndicator>>()
            .single(app.world())
            .unwrap();
        assert_eq!(*vis, Visibility::Inherited);
        assert!(tf.translation.x < -180.0, "pinned to left edge");

        // Break the cage -> hides permanently.
        app.world_mut().get_mut::<Cage>(cage_e).unwrap().broken = true;
        app.update();
        let vis = app
            .world_mut()
            .query_filtered::<&Visibility, With<HudRescueIndicator>>()
            .single(app.world())
            .unwrap();
        assert_eq!(*vis, Visibility::Hidden);
    }
}
