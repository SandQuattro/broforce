//! Bottom-left player HUD from `PlayerHUDPrefab` on the original UI camera.
//!
//! The original HUD lives on a separate `UICamera` with orthographicSize 128
//! while the gameplay camera has orthographicSize ~130.052 (454 units across
//! at 1728x990). UI world coordinates therefore render ~1.6% larger than
//! gameplay world units; `K` converts the runtime layout into our camera-child
//! coordinates.

use bevy::prelude::*;

use crate::assets::HudSprites;
use crate::player::Player;

#[derive(Component)]
pub struct HudAvatar;

/// A `GrenadeIcon1..6` pip slot; hidden when `idx >= special_ammo`.
#[derive(Component)]
pub struct HudGrenadePip(pub usize);

#[derive(Component)]
pub struct HudLivesText;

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
